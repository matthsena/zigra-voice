//! Texto → blocos de som comprimido (linguagem e difusão) → áudio.
use super::*;
use half::{slice::HalfFloatSliceExt, vec::HalfFloatVecExt};
use ort::{
    memory::{AllocationDevice, AllocatorType, MemoryInfo, MemoryType},
    session::Session,
    value::{DynValue, Tensor, TensorRef, ValueType},
};
use std::f32::consts::FRAC_PI_2;

const LARGURA: usize = 2048;
/// Abrem e fecham a referência e abrem a fala.
const REFERENCIA: [i64; 2] = [103, 104];
const FALA: i64 = 101;
/// Passos da difusão. O primeiro só desloca o tempo e dispensa a rede.
const PASSOS: usize = 6;
/// Peso da diferença entre gerar com e sem o contexto.
const REFORCO: f32 = 2.;
/// Amostras de cada bloco na saída, em 48 kHz.
const AMOSTRAS: usize = 7680;

/// Roda um grafo com entradas e saídas decimais.
fn rodar<const E: usize, const S: usize>(
    rede: &mut Session,
    entradas: [(&str, &[usize], &[f32]); E],
) -> Result<[Vec<f32>; S]> {
    let entradas = entradas
        .into_iter()
        .map(|(nome, forma, v)| Ok((nome, TensorRef::from_array_view((forma, v))?)))
        .collect::<Result<Vec<_>>>()?;
    let saidas = rede.run(entradas)?;
    let saidas = saidas
        .values()
        .map(|v| Ok(v.try_extract_tensor::<f32>()?.1.to_vec()))
        .collect::<Result<Vec<_>>>()?;
    saidas.try_into().ok().context("Grafo inesperado")
}

/// Um modelo de linguagem e, na placa, a memória do que ele já leu.
struct Linguagem {
    rede: Session,
    camadas: usize,
    memoria: [DynValue; 2],
}
const PASSADO: [&str; 2] = ["past_key", "past_value"];
const PRESENTE: [&str; 2] = ["present_key", "present_value"];
impl Linguagem {
    fn abrir(arquivo: &Path) -> Result<Self> {
        let rede = motor::sessao(arquivo, true)?;
        let entrada = rede.inputs().iter().find(|e| e.name() == PASSADO[0]);
        let Some(ValueType::Tensor { shape, .. }) = entrada.map(|e| e.dtype()) else {
            anyhow::bail!("Grafo inesperado");
        };
        let camadas = shape[0] as usize;
        Ok(Self {
            memoria: Self::vazia(camadas)?,
            camadas,
            rede,
        })
    }
    fn vazia(camadas: usize) -> Result<[DynValue; 2]> {
        let nada = || Tensor::from_array(([camadas, 1, 2, 0, 128], Vec::<half::f16>::new()));
        Ok([nada()?.into_dyn(), nada()?.into_dyn()])
    }
    fn esquecer(&mut self) -> Result<()> {
        self.memoria = Self::vazia(self.camadas)?;
        Ok(())
    }
    /// Lê mais vetores e devolve um de saída para cada um.
    fn ler(&mut self, vetores: &[f32]) -> Result<Vec<f32>> {
        let na_placa = MemoryInfo::new(
            AllocationDevice::CUDA,
            0,
            AllocatorType::Device,
            MemoryType::Default,
        )?;
        let na_cpu = MemoryInfo::new(
            AllocationDevice::CPU,
            0,
            AllocatorType::Device,
            MemoryType::CPUOutput,
        )?;
        let forma = [1, vetores.len() / LARGURA, LARGURA];
        let vetores = Tensor::from_array((forma, Vec::<half::f16>::from_f32_slice(vetores)))?;
        let mut ligacao = self.rede.create_binding()?;
        ligacao.bind_input("inputs_embeds", &vetores)?;
        ligacao.bind_output_to_device("hidden", &na_cpu)?;
        for i in 0..2 {
            ligacao.bind_input(PASSADO[i], &self.memoria[i])?;
            ligacao.bind_output_to_device(PRESENTE[i], &na_placa)?;
        }
        let mut saida = self.rede.run_binding(&ligacao)?;
        for (memoria, nome) in self.memoria.iter_mut().zip(PRESENTE) {
            *memoria = saida.remove(nome).context("Memória ausente")?;
        }
        let (_, lidos) = saida["hidden"].try_extract_tensor::<half::f16>()?;
        Ok(lidos.to_f32_vec())
    }
}

struct Gerador {
    simbolos: bpe::Bpe,
    vetores: Session,
    blocos: Session,
    linguagem: Linguagem,
    ajuste: Session,
    fusao: Session,
    residual: Linguagem,
    saida: Session,
    difusao: Session,
    decodificador: Session,
    sorteio: Sorteio,
}
impl Gerador {
    fn abrir(dir: &Path) -> Result<Self> {
        let abrir = |nome: &str| motor::sessao(&dir.join(nome), true);
        Ok(Self {
            simbolos: bpe::Bpe::abrir(&dir.join("tokenizer.json"))?,
            vetores: motor::sessao(&dir.join("text_embed.onnx"), false)?,
            blocos: abrir("feat_encoder.onnx")?,
            linguagem: Linguagem::abrir(&dir.join("base_lm.onnx"))?,
            ajuste: abrir("fsq.onnx")?,
            fusao: abrir("fusion.onnx")?,
            residual: Linguagem::abrir(&dir.join("residual_lm.onnx"))?,
            saida: abrir("heads.onnx")?,
            difusao: abrir("estimator.onnx")?,
            decodificador: abrir("vae_decoder.onnx")?,
            sorteio: Sorteio::novo(),
        })
    }

    fn ler(&self, texto: &str) -> Vec<i64> {
        let partes = self
            .simbolos
            .separar(&format!("▁{}", texto.replace(' ', "▁")));
        let ids = &self.simbolos.ids;
        let mut lidos = vec![];
        for p in partes {
            match ids.get(&p) {
                Some(id) => lidos.push(*id),
                // Letras fora do vocabulário são lidas byte a byte.
                None => lidos.extend(p.bytes().filter_map(|b| ids.get(&format!("<0x{b:02X}>")))),
            }
        }
        lidos
    }

    /// Lê vetores nos dois modelos e devolve o último de cada um.
    fn continuar(
        &mut self,
        vetores: &[f32],
        som: &[f32],
        de_som: &[bool],
    ) -> Result<[Vec<f32>; 2]> {
        let forma = [1, de_som.len(), LARGURA];
        let mut lidos = self.linguagem.ler(vetores)?;
        let [ajustados] = rodar(&mut self.ajuste, [("hidden", &forma, &lidos)])?;
        for (i, _) in de_som.iter().enumerate().filter(|(_, s)| **s) {
            let faixa = i * LARGURA..(i + 1) * LARGURA;
            lidos[faixa.clone()].copy_from_slice(&ajustados[faixa]);
        }
        let entradas = [
            ("lm_out", &forma[..], &lidos[..]),
            ("feat_embed", &forma, som),
        ];
        let [juntos] = rodar(&mut self.fusao, entradas)?;
        let restantes = self.residual.ler(&juntos)?;
        let ultimo = |v: Vec<f32>| v[v.len() - LARGURA..].to_vec();
        Ok([ultimo(lidos), ultimo(restantes)])
    }

    /// Transforma ruído no próximo bloco de som, por passos de Euler.
    fn difundir(&mut self, contexto: &[f32], anterior: &[f32]) -> Result<Vec<f32>> {
        // Duas versões em paralelo: a segunda não conhece o contexto.
        let contexto = [contexto, &[0.; LARGURA][..]].concat();
        let anterior = transpor(anterior, CANAIS).repeat(2);
        let mut som: Vec<f32> = (0..BLOCO).map(|_| self.sorteio.normal()).collect();
        let tempo = |i: usize| {
            let s = 1. - i as f32 / PASSOS as f32;
            (FRAC_PI_2 * s).cos() - 1. + 2. * s
        };
        for i in 1..PASSOS {
            let entradas = [
                ("x", &[2, CANAIS, 4][..], &som.repeat(2)[..]),
                ("mu", &[2, LARGURA], &contexto),
                ("t", &[2], &[tempo(i); 2]),
                ("cond", &[2, CANAIS, 4], &anterior),
                ("dt", &[2], &[0.; 2]),
            ];
            let [direcao] = rodar(&mut self.difusao, entradas)?;
            let (com, sem) = direcao.split_at(BLOCO);
            let produto = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
            let escala = produto(com, sem) / (produto(sem, sem) + 1e-8);
            for ((x, c), s) in som.iter_mut().zip(com).zip(sem) {
                let s = s * escala;
                *x -= (tempo(i) - tempo(i + 1)) * (s + REFORCO * (c - s));
            }
        }
        Ok(transpor(&som, 4))
    }

    /// Continua a gravação com um texto novo. Diz também se a leitura terminou.
    fn falar(&mut self, voz: &Identidade, texto: &str) -> Result<(Vec<f32>, bool)> {
        let limite = 6 * self.ler(texto).len() + 10;
        let texto = self.ler(&format!("{} {texto}", voz.texto));
        let blocos = voz.som.len() / BLOCO;
        let vazios = vec![0; blocos];
        let simbolos = [
            &REFERENCIA[..1],
            &vazios,
            &REFERENCIA[1..],
            &texto,
            &[FALA],
            &vazios,
        ]
        .concat();
        // A gravação entra duas vezes: como exemplo da voz e como a fala a continuar.
        let n = simbolos.len();
        let mut som = vec![0.; n * BLOCO];
        som[BLOCO..][..voz.som.len()].copy_from_slice(&voz.som);
        som[(n - blocos) * BLOCO..].copy_from_slice(&voz.som);
        let de_som: Vec<_> = (0..n)
            .map(|i| (1..=blocos).contains(&i) || i >= n - blocos)
            .collect();
        let entrada = [("patches", &[1, n, 4, CANAIS][..], &som[..])];
        let [mut som] = rodar(&mut self.blocos, entrada)?;
        let saida = self
            .vetores
            .run(ort::inputs!["input_ids" => Tensor::from_array(([1, n], simbolos))?])?;
        let mut vetores = saida[0].try_extract_tensor::<f32>()?.1.to_vec();
        drop(saida);
        let (linhas, _) = vetores.as_chunks_mut::<LARGURA>();
        let (sons, _) = som.as_chunks_mut::<LARGURA>();
        for ((v, s), de_som) in linhas.iter_mut().zip(sons).zip(&de_som) {
            if *de_som {
                *v = *s;
            } else {
                s.fill(0.);
            }
        }

        self.linguagem.esquecer()?;
        self.residual.esquecer()?;
        let mut estado = self.continuar(&vetores, &som, &de_som)?;
        // O decodificador ouve o fim da gravação para emendar sem estalo.
        let emenda = blocos.min(4);
        let mut falado = voz.som[(blocos - emenda) * BLOCO..].to_vec();
        let mut terminou = false;
        for i in 0..limite {
            let forma = [1, LARGURA];
            let entradas = [
                ("lm_hidden", &forma[..], &estado[0][..]),
                ("residual_hidden", &forma, &estado[1]),
            ];
            let [contexto, parar] = rodar(&mut self.saida, entradas)?;
            let bloco = self.difundir(&contexto, &falado[falado.len() - BLOCO..])?;
            falado.extend_from_slice(&bloco);
            terminou = i > 2 && parar[1] > parar[0];
            if terminou {
                break;
            }
            let entrada = [("patches", &[1, 1, 4, CANAIS][..], &bloco[..])];
            let [vetor] = rodar(&mut self.blocos, entrada)?;
            estado = self.continuar(&vetor, &vetor, &[true])?;
        }
        Ok((self.decodificar(&falado, emenda)?, terminou))
    }
    /// Áudio dos blocos a partir de `inicio`.
    fn decodificar(&mut self, blocos: &[f32], inicio: usize) -> Result<Vec<f32>> {
        // Em partes, para poupar a memória da placa. A rede só olha para trás, e
        // nunca além de quatro blocos: o resultado é o mesmo.
        let n = blocos.len() / BLOCO;
        let mut som = Vec::with_capacity((n - inicio) * AMOSTRAS);
        for parte in (inicio..n).step_by(8) {
            let antes = parte.saturating_sub(4);
            let trecho = &blocos[antes * BLOCO..(parte + 8).min(n) * BLOCO];
            let quadros = trecho.len() / CANAIS;
            let entrada = [(
                "latent",
                &[1, CANAIS, quadros][..],
                &transpor(trecho, CANAIS)[..],
            )];
            let [novo] = rodar(&mut self.decodificador, entrada)?;
            som.extend_from_slice(&novo[(parte - antes) * AMOSTRAS..]);
        }
        Ok(som)
    }

    fn atender(&mut self, p: Pedido) -> Result<Vec<i16>> {
        let voz = Identidade::abrir(&p.voz)?;
        let letras = p.texto.chars().filter(|c| c.is_alphanumeric()).count();
        let mut fala = vec![];
        for _ in 0..3 {
            let (nova, terminou) = self.falar(&voz, &p.texto)?;
            // Ninguém fala mais de 30 letras por segundo.
            let bastante = nova.len() * 30 >= letras * 48_000;
            if nova.len() > fala.len() || terminou {
                fala = nova;
            }
            // Sem fim ou curta demais, a leitura se perdeu: tenta outra.
            if terminou && bastante {
                break;
            }
        }
        let fala: Vec<_> = fala.into_iter().map(f64::from).collect();
        let fala = clonagem::reamostrar(&fala, 48_000, audio::TAXA);
        let fala: Vec<_> = fala.into_iter().map(|x| x as f32).collect();
        let fala = motor::aparar(&fala).to_vec();
        let fala = ritmo::ajustar(fala, p.ritmo);
        let fala = if voz.forca > 0.001 {
            clonagem::timbre::equilibrar(&fala, &voz.alvo, voz.forca)?
        } else {
            fala
        };
        Ok(audio::em_i16(&fala))
    }
}

pub fn executar(dir: &Path) -> Result<()> {
    let mut gerador = Gerador::abrir(dir)?;
    motor::atender(true, |p| gerador.atender(p))
}
