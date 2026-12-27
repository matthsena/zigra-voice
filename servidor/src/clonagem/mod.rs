//! Cria uma voz da Kokoro a partir de uma gravação, sem Python.
//! Adaptação em Rust de enroll.py do inno-kokoro 0.4.0 (Apache-2.0, ver LICENSE).
//! Roda em um processo próprio: a memória do modelo é devolvida ao terminar.
use super::*;
use anyhow::ensure;
use ort::value::Tensor;
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use safetensors::{Dtype, SafeTensors};
use std::{f64::consts::PI, io::Write, path::Path};

mod continuacao;
mod entrada;
mod espectro;
mod identidade;
mod limpeza;
mod minimos;
mod prosodia;
pub mod timbre;
mod tom;
mod transcricao;

pub use entrada::reamostrar;

/// Taxa da gravação de referência guardada com a voz.
const TAXA: usize = 44_100;
const LINHAS: usize = 510;
const METADE: usize = 128;

fn rms(v: &[f64]) -> f64 {
    (v.iter().map(|x| x * x).sum::<f64>() / v.len().max(1) as f64).sqrt()
}
/// Volume de cada quadro completo de N amostras.
fn volumes<const N: usize>(som: &[f64]) -> Vec<f64> {
    som.as_chunks::<N>().0.iter().map(|q| rms(q)).collect()
}
/// Transformada de Fourier direta e inversa.
fn fourier(n: usize) -> [Arc<dyn Fft<f64>>; 2] {
    let mut p = FftPlanner::new();
    [p.plan_fft_forward(n), p.plan_fft_inverse(n)]
}
fn maximo(v: &[f64]) -> f64 {
    v.iter().copied().fold(0., f64::max)
}
/// Primeiro índice do maior valor.
fn argmax<T: PartialOrd>(v: &[T]) -> usize {
    let mut i = 0;
    for (j, x) in v.iter().enumerate() {
        if *x > v[i] {
            i = j;
        }
    }
    i
}
/// Quantil com interpolação linear.
fn quantil(v: &[f64], q: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_unstable_by(f64::total_cmp);
    let Some(ultimo) = v.len().checked_sub(1) else {
        return 0.;
    };
    let pos = q * ultimo as f64;
    let i = pos as usize;
    v[i] + (v[(i + 1).min(ultimo)] - v[i]) * pos.fract()
}
fn hann(n: usize, periodo: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2. * PI * i as f64 / periodo as f64).cos())
        .collect()
}
/// Semitons em relação a 100 Hz.
fn semitons(hz: f64) -> f64 {
    12. * (hz / 100.).log2()
}
/// Média e desvio padrão, amostral ou populacional.
fn estatisticas(v: &[f64], amostral: bool) -> [f64; 2] {
    let media = v.iter().sum::<f64>() / v.len() as f64;
    let soma = v.iter().map(|x| (x - media).powi(2)).sum::<f64>();
    let n = (v.len() - usize::from(amostral)).max(1);
    [media, (soma / n as f64).sqrt()]
}

/// Tabelas do inno-kokoro usadas depois do codificador de voz.
struct Tabelas {
    inclinacao: Vec<f32>,
    linhas: Vec<f32>,
    medidas: Vec<f32>,
    notas: Vec<f32>,
    ajuste: Vec<f32>,
    media: Vec<f32>,
    desvio: Vec<f32>,
    alcance: f64,
    escala: [f64; 3],
    pena: f64,
    brilho: [f64; 2],
}
impl Tabelas {
    fn abrir(caminho: &Path) -> Result<Self> {
        let bytes = fs::read(caminho).context("Modelo de clonagem ausente")?;
        let (_, cabecalho) = SafeTensors::read_metadata(&bytes)?;
        let meta = cabecalho
            .metadata()
            .as_ref()
            .context("Modelo de clonagem sem metadados")?;
        let texto = |k: &str| {
            meta.get(k)
                .with_context(|| format!("Modelo de clonagem sem {k}"))
        };
        let valor = |k: &str| -> Result<f64> { Ok(texto(k)?.parse()?) };
        let pesos = SafeTensors::deserialize(&bytes)?;
        let tensor = |nome: &str, forma: &[usize]| -> Result<Vec<f32>> {
            let t = pesos.tensor(nome)?;
            ensure!(
                t.dtype() == Dtype::F32 && t.shape() == forma,
                "Formato inesperado em {nome}"
            );
            Ok(vozes::decimais(t.data()))
        };
        let vozes = texto("blend_names")?.split(',').count();
        let escala = texto("blend_scale")?
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<f64>, _>>()?;
        Ok(Self {
            inclinacao: tensor("heads.tilt.weight", &[2 * METADE, 1])?,
            linhas: tensor("blend.rows", &[vozes, LINHAS, METADE])?,
            medidas: tensor("blend.stats", &[vozes, 3])?,
            notas: tensor("blend.grades", &[vozes])?,
            ajuste: tensor("head.W", &[3, METADE])?,
            media: tensor("head.mu", &[2])?,
            desvio: tensor("head.sd", &[2])?,
            alcance: valor("blend_gate")?,
            escala: escala.try_into().ok().context("Escala inesperada")?,
            pena: valor("grade_pen")?,
            brilho: [valor("tilt_mean")?, valor("tilt_sd")?],
        })
    }

    /// Vozes prontas cuja combinação não negativa mais se aproxima do tom, da
    /// variação e do ritmo medidos. Tons distantes ficam fora da conta.
    fn mistura(&self, z: [f64; 3]) -> Vec<(usize, f64)> {
        let medidas = self.medidas.as_chunks::<3>().0;
        let distancia: Vec<_> = medidas.iter().map(|m| (m[0] as f64 - z[0]).abs()).collect();
        let mut ordem = distancia.clone();
        ordem.sort_unstable_by(f64::total_cmp);
        // Fora do alcance usual, amplia até a terceira voz mais próxima.
        let limite = self.alcance.max(ordem[2]);
        let vozes: Vec<_> = (0..medidas.len())
            .filter(|&i| distancia[i] <= limite)
            .collect();
        // Três medidas, a soma dos pesos em 1 e uma pena por voz de nota baixa.
        let mut b: Vec<_> = (0..3).map(|i| z[i] / self.escala[i]).collect();
        b.resize(4 + vozes.len(), 0.);
        b[3] = 10.;
        let colunas: Vec<_> = vozes
            .iter()
            .enumerate()
            .map(|(j, &v)| {
                let mut c = vec![0.; b.len()];
                for i in 0..3 {
                    c[i] = medidas[v][i] as f64 / self.escala[i];
                }
                c[3] = 10.;
                c[4 + j] = self.pena * (2. - self.notas[v] as f64).max(0.);
                c
            })
            .collect();
        let pesos = minimos::nao_negativos(&colunas, &b);
        let total: f64 = pesos.iter().sum();
        vozes
            .into_iter()
            .zip(pesos)
            .map(|(v, p)| (v, p / total))
            .filter(|(_, p)| *p > 1e-3)
            .collect()
    }

    /// Junta o timbre (primeira metade) e a prosódia (segunda) nas 510 linhas.
    fn montar(&self, estilo: &[f32], som: &[f64]) -> Vec<f32> {
        let em_16k = entrada::reamostrar(som, TAXA, 16_000);
        let teto = prosodia::teto(&em_16k);
        let [tom, variacao] = prosodia::medir(&em_16k, teto);
        let mistura = self.mistura([tom, variacao, prosodia::ritmo(som)]);
        let ajuste = tom::medir(som, teto).map(|m| {
            let x: [f64; 2] =
                std::array::from_fn(|i| (m[i] - self.media[i] as f64) / self.desvio[i] as f64);
            let w = |i: usize, j: usize| self.ajuste[i * METADE + j] as f64;
            std::array::from_fn::<f64, METADE, _>(|j| x[0] * w(0, j) + x[1] * w(1, j) + w(2, j))
        });
        let brilho = (espectro::inclinacao(som) - self.brilho[0]) / self.brilho[1];
        let timbre: Vec<_> = estilo[..METADE]
            .iter()
            .zip(&self.inclinacao)
            .map(|(e, d)| (*e as f64 + *d as f64 * brilho) as f32)
            .collect();
        let mut voz = Vec::with_capacity(LINHAS * 2 * METADE);
        for linha in 0..LINHAS {
            voz.extend_from_slice(&timbre);
            voz.extend((0..METADE).map(|j| {
                let base = mistura
                    .iter()
                    .map(|&(v, p)| p * self.linhas[(v * LINHAS + linha) * METADE + j] as f64)
                    .sum::<f64>();
                (base + ajuste.map_or(0., |a| a[j])) as f32
            }));
        }
        voz
    }
}

/// Matriz da voz para a Kokoro, a partir da gravação em 44,1 kHz mono.
fn criar(som: &[f64], modelo: &Path) -> Result<Vec<f32>> {
    // O modelo mede só os primeiros 30 segundos.
    let trecho = &som[..som.len().min(30 * TAXA)];
    let tabelas = Tabelas::abrir(modelo)?;
    let mel = espectro::mel(&entrada::reamostrar(trecho, TAXA, 16_000));
    let mut rede = motor::sessao(&modelo.with_file_name("model.onnx"), false)?;
    let saida = rede.run(ort::inputs![
        "fbank" => Tensor::from_array(([1, mel.len() / 80, 80], mel))?
    ])?;
    let (_, estilo) = saida["style"].try_extract_tensor::<f32>()?;
    ensure!(estilo.len() == 2 * METADE, "Estilo inesperado");
    let voz = tabelas.montar(estilo, trecho);
    if !voz.iter().all(|x| x.is_finite()) {
        return Err(recusar(
            "A voz criada saiu com defeito; tente outra gravação.",
        ));
    }
    Ok(voz)
}

/// Ponto de entrada de `--clonar`. Escreve voz.wav, voz.npy e a identidade para
/// o modelo de voz ao lado do envio. Uma recusa sai em texto na saída padrão; falhas internas, no terminal.
pub fn executar(audio: &Path, modelos: &Path, modelo: replica::Modelo) -> Result<()> {
    let feito = (|| -> Result<()> {
        // As recusas da leitura já são mensagens para a pessoa.
        let som = entrada::referencia(audio).map_err(|e| recusar(e.to_string()))?;
        let dir = modelos.join(modelo.pasta());
        let identidade = audio
            .with_file_name("voz")
            .with_extension(modelo.extensao());
        match modelo {
            replica::Modelo::VoxCpm => continuacao::criar(&som, &dir)?.gravar(&identidade)?,
            replica::Modelo::Chatterbox => identidade::criar(&som, &dir)?.gravar(&identidade)?,
        }
        let voz = criar(&som, &modelos.join("inno-kokoro/model.safetensors"))?;
        vozes::gravar(&voz, fs::File::create(audio.with_file_name("voz.npy"))?)?;
        let pcm: Vec<_> = som.iter().map(|x| *x as f32).collect();
        let pcm = audio::em_i16(&pcm);
        let mut wav = fs::File::create(audio.with_file_name("voz.wav"))?;
        wav.write_all(&audio::cabecalho(pcm.len() as u64 * 2, TAXA)?)?;
        wav.write_all(&audio::pcm(&pcm))?;
        Ok(())
    })();
    if let Err(e) = &feito
        && e.is::<Falha>()
    {
        print!("{e}");
        std::process::exit(1);
    }
    feito
}
