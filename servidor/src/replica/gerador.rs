//! Texto → símbolos de fala (modelo de linguagem) → áudio (decodificador).
use super::*;
use half::f16;
use ort::{
    memory::{AllocationDevice, Allocator, AllocatorType, MemoryInfo, MemoryType},
    session::Session,
    value::{DynTensor, Tensor, ValueType},
};
use std::hash::{BuildHasher, Hasher, RandomState};

/// Abre e fecha a sequência de texto e a de fala.
const TEXTO: [i64; 2] = [255, 0];
pub const INICIO: i64 = 6561;
const FIM: i64 = 6562;
const SAIDAS: usize = 8194;
/// Posições na memória de atenção: a voz, o texto e até 24 segundos de fala.
const CAPACIDADE: usize = 1024;
const TEMPERATURA: f64 = 0.6;
/// Peso da diferença entre ler com e sem o texto.
const REFORCO: f64 = 0.5;
const REPETICAO: f64 = 1.2;
/// Descarta símbolos bem menos prováveis que o melhor.
const MINIMO: f64 = 0.05;
const ACUMULADO: f64 = 0.95;
/// Amostras por símbolo: 25 por segundo em 24 kHz.
const AMOSTRAS: usize = audio::TAXA / 25;

/// Vetores de cada símbolo e de cada posição, em 16 bits.
struct Tabela(Vec<[u8; 2]>);
impl Tabela {
    fn abrir(pesos: &SafeTensors, nome: &str) -> Result<Self> {
        let t = pesos.tensor(nome)?;
        ensure!(t.dtype() == Dtype::F16 && t.shape()[1] == LARGURA);
        Ok(Self(t.data().as_chunks::<2>().0.to_vec()))
    }
    fn linha(&self, i: usize) -> impl Iterator<Item = f32> {
        self.0[i * LARGURA..][..LARGURA]
            .iter()
            .map(|b| f16::from_le_bytes(*b).to_f32())
    }
}

/// Números aleatórios (SplitMix64). Gerar de novo dá outra leitura do texto.
struct Sorteio(u64);
impl Sorteio {
    fn novo() -> Self {
        Self(RandomState::new().build_hasher().finish())
    }
    fn proximo(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Escolhe o próximo símbolo a partir das notas com e sem o texto.
fn escolher(com: &[f32], sem: &[f32], ditos: &[i64], sorteio: &mut Sorteio) -> i64 {
    let mut notas: Vec<f64> = com
        .iter()
        .zip(sem)
        .map(|(c, s)| f64::from(*c) + REFORCO * f64::from(c - s))
        .collect();
    let mut vistos = ditos.to_vec();
    vistos.sort_unstable();
    vistos.dedup();
    for i in vistos {
        let n = &mut notas[i as usize];
        *n = if *n < 0. {
            *n * REPETICAO
        } else {
            *n / REPETICAO
        };
    }
    let maior = notas.iter().copied().fold(f64::MIN, f64::max);
    let mut chances: Vec<_> = notas
        .iter()
        .map(|n| ((n - maior) / TEMPERATURA).exp())
        .zip(0i64..)
        .filter(|(p, _)| *p >= MINIMO)
        .collect();
    chances.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let total: f64 = chances.iter().map(|c| c.0).sum();
    let mut soma = 0.;
    let mantidas = chances
        .iter()
        .take_while(|(p, _)| {
            let cabe = soma < ACUMULADO * total;
            soma += p;
            cabe
        })
        .count();
    chances.truncate(mantidas);
    let total: f64 = chances.iter().map(|c| c.0).sum();
    let mut alvo = sorteio.proximo() * total;
    for (p, i) in &chances {
        alvo -= p;
        if alvo < 0. {
            return *i;
        }
    }
    chances[0].1
}

struct Gerador {
    linguagem: Session,
    decodificador: Session,
    memoria: Vec<(String, DynTensor)>,
    leitor: leitura::Leitor,
    texto: [Tabela; 2],
    fala: [Tabela; 2],
    voz: Option<(PathBuf, Identidade)>,
    sorteio: Sorteio,
}
impl Gerador {
    fn abrir(dir: &Path, gpu: bool) -> Result<Self> {
        let grafo = if gpu {
            conversao::LINGUAGEM_GPU
        } else {
            conversao::LINGUAGEM_CPU
        };
        let linguagem = motor::sessao(&dir.join(grafo), gpu)?;
        let decodificador = motor::sessao(&dir.join("conditional_decoder.onnx"), gpu)?;
        let na_placa;
        let reserva = if gpu {
            let info = MemoryInfo::new(
                AllocationDevice::CUDA,
                0,
                AllocatorType::Device,
                MemoryType::Default,
            )?;
            na_placa = Allocator::new(&linguagem, info)?;
            &na_placa
        } else {
            linguagem.allocator()
        };
        // Um espaço fixo por camada, reaproveitado em todas as gerações: a
        // entrada e a saída apontam para ele, e nada é copiado entre os passos.
        let memoria = linguagem
            .inputs()
            .iter()
            .filter(|e| e.name().starts_with("past_key_values."))
            .map(|e| {
                let ValueType::Tensor { ty, .. } = e.dtype() else {
                    anyhow::bail!("Grafo inesperado");
                };
                let t = DynTensor::new(reserva, *ty, [2, 16, CAPACIDADE, 64])?;
                Ok((e.name().to_owned(), t))
            })
            .collect::<Result<_>>()?;
        let bytes = fs::read(dir.join(conversao::TABELAS))?;
        let pesos = SafeTensors::deserialize(&bytes)?;
        let tabela = |nome: &str| Tabela::abrir(&pesos, nome);
        Ok(Self {
            memoria,
            leitor: leitura::Leitor::abrir(&dir.join("grapheme_mtl_merged_expanded_v1.json"))?,
            texto: [
                tabela("text_emb.weight")?,
                tabela("text_pos_emb.emb.weight")?,
            ],
            fala: [
                tabela("speech_emb.weight")?,
                tabela("speech_pos_emb.emb.weight")?,
            ],
            voz: None,
            sorteio: Sorteio::novo(),
            linguagem,
            decodificador,
        })
    }

    /// Símbolos de fala para o texto e se a leitura chegou ao fim.
    fn falar(&mut self, condicao: &[f32], texto: &str) -> Result<(Vec<i64>, bool)> {
        let ids: Vec<_> = [&TEXTO[..1], &self.leitor.ler(texto), &TEXTO[1..]].concat();
        let abertura = CONDICAO + ids.len() + 2;
        ensure!(abertura + 100 < CAPACIDADE, "Trecho longo demais");
        let letras = texto.chars().count();
        // Fala lenta usa uns três símbolos por letra.
        let limite = (60 + 4 * letras).min(CAPACIDADE - abertura);
        // Duas leituras em paralelo: a segunda não conhece o texto.
        let mut entrada = Vec::with_capacity(2 * abertura * LARGURA);
        for com_texto in [1., 0.] {
            entrada.extend_from_slice(condicao);
            for (i, id) in ids.iter().enumerate() {
                let simbolo = self.texto[0].linha(*id as usize);
                let posicao = self.texto[1].linha(i);
                entrada.extend(simbolo.zip(posicao).map(|(s, p)| s * com_texto + p));
            }
            for _ in 0..2 {
                entrada.extend(self.simbolo(INICIO, 0));
            }
        }
        let na_cpu = MemoryInfo::new(
            AllocationDevice::CPU,
            0,
            AllocatorType::Device,
            MemoryType::CPUOutput,
        )?;
        let mut ligacao = self.linguagem.create_binding()?;
        for (nome, espaco) in &mut self.memoria {
            ligacao.bind_input(nome.as_str(), espaco)?;
            ligacao.bind_output(nome.replace("past_key_values", "present"), espaco)?;
        }
        let mut ditos = vec![INICIO];
        let mut total = 0;
        loop {
            let n = entrada.len() / (2 * LARGURA);
            total += n;
            let vetores = Tensor::from_array(([2, n, LARGURA], entrada))?;
            let mascara = Tensor::from_array(([2, total], vec![1i64; 2 * total]))?;
            ligacao.bind_input("inputs_embeds", &vetores)?;
            ligacao.bind_input("attention_mask", &mascara)?;
            ligacao.bind_output_to_device("logits", &na_cpu)?;
            let saida = self.linguagem.run_binding(&ligacao)?;
            let (_, notas) = saida["logits"].try_extract_tensor::<f32>()?;
            let ultima = |leitura: usize| &notas[(leitura * n - 1) * SAIDAS..][..SAIDAS];
            let simbolo = escolher(ultima(1), ultima(2), &ditos, &mut self.sorteio);
            drop(saida);
            if simbolo == FIM || ditos.len() > limite {
                ditos.remove(0);
                ditos.retain(|s| *s < INICIO);
                return Ok((ditos, simbolo == FIM));
            }
            let vetor: Vec<_> = self.simbolo(simbolo, ditos.len()).collect();
            entrada = [&vetor[..], &vetor].concat();
            ditos.push(simbolo);
        }
    }
    fn simbolo(&self, id: i64, posicao: usize) -> impl Iterator<Item = f32> {
        let [simbolos, posicoes] = &self.fala;
        simbolos
            .linha(id as usize)
            .zip(posicoes.linha(posicao))
            .map(|(a, b)| a + b)
    }

    fn atender(&mut self, p: Pedido) -> Result<Vec<i16>> {
        if self.voz.as_ref().is_none_or(|v| v.0 != p.voz) {
            self.voz = Some((p.voz.clone(), Identidade::abrir(&p.voz)?));
        }
        let (_, voz) = self.voz.take().context("Voz ausente")?;
        let feito = self.narrar(&voz, &p);
        self.voz = Some((p.voz, voz));
        feito
    }
    fn narrar(&mut self, voz: &Identidade, p: &Pedido) -> Result<Vec<i16>> {
        let letras = p.texto.chars().filter(|c| c.is_alphanumeric()).count();
        let mut fala = vec![];
        for _ in 0..3 {
            let (nova, terminou) = self.falar(&voz.condicao, &p.texto)?;
            let bastante = nova.len() * 10 >= letras * 7;
            if nova.len() > fala.len() || terminou {
                fala = nova;
            }
            // Sem fim ou curta demais, a leitura se perdeu: tenta outra.
            if terminou && bastante {
                break;
            }
        }
        if fala.is_empty() {
            return Ok(vec![]);
        }
        let simbolos = [&voz.tokens[..], &fala].concat();
        let saida = self.decodificador.run(ort::inputs![
            "speech_tokens" => Tensor::from_array(([1, simbolos.len()], simbolos))?,
            "speaker_embeddings" => Tensor::from_array(([1, 192], voz.timbre.clone()))?,
            "speaker_features" =>
                Tensor::from_array(([1, voz.mel.len() / 80, 80], voz.mel.clone()))?
        ])?;
        let (_, som) = saida["waveform"].try_extract_tensor::<f32>()?;
        // O último símbolo soa como um estalo.
        let n = (fala.len().max(2) - 1) * AMOSTRAS;
        let som = motor::aparar(&som[..n.min(som.len())]);
        Ok(audio::em_i16(&ritmo::ajustar(som.to_vec(), p.ritmo)))
    }
}

pub fn executar(dir: &Path) -> Result<()> {
    let mut gerador = None;
    if motor::quer_gpu() {
        match Gerador::abrir(dir, true) {
            Ok(g) => gerador = Some(g),
            Err(e) => eprintln!("CUDA indisponível: {e:#}. Usando CPU."),
        }
    }
    let gpu = gerador.is_some();
    let mut gerador = match gerador {
        Some(g) => g,
        None => Gerador::abrir(dir, false)?,
    };
    motor::atender(gpu, |p| gerador.atender(p))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sorteio_respeita_os_filtros() {
        let mut com = vec![0f32; SAIDAS];
        com[10] = 20.;
        com[11] = 19.8;
        com[12] = 12.;
        let sem = vec![0f32; SAIDAS];
        let mut sorteio = Sorteio(7);
        let mut vistos: Vec<_> = (0..200)
            .map(|_| escolher(&com, &sem, &[INICIO], &mut sorteio))
            .collect();
        vistos.sort_unstable();
        vistos.dedup();
        assert_eq!(vistos, [10, 11]);
        // Depois de dito, o símbolo perde força.
        assert_eq!(escolher(&com, &sem, &[INICIO, 10], &mut sorteio), 11);
    }
}
