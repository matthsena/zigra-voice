//! Rastreamento por autocorrelação (Boersma, 1993), adaptado de pitch.py
//! do inno-kokoro 0.4.0, Apache-2.0. A cabeça de prosódia foi treinada
//! com janelas de três períodos e decisões de vozeamento a cada 10 ms.
use super::*;

const PERIODO: usize = TAXA / 60;
const JANELA: usize = 3 * PERIODO;
const LAGS: usize = PERIODO + 20;
const FFT: usize = 3072;

#[derive(Clone, Copy)]
struct Candidato {
    hz: f64,
    forca: f64,
    anterior: usize,
}

struct Analise {
    fft: std::sync::Arc<dyn rustfft::Fft<f64>>,
    inversa: std::sync::Arc<dyn rustfft::Fft<f64>>,
    janela: Vec<f64>,
    norma: Vec<f64>,
    nucleo: [[f64; 35]; 9],
    buf: Vec<Complex<f64>>,
}

impl Analise {
    fn nova() -> Self {
        let mut p = FftPlanner::new();
        let janela = hann(JANELA, JANELA - 1);
        let mut a = Self {
            fft: p.plan_fft_forward(FFT),
            inversa: p.plan_fft_inverse(FFT),
            janela,
            norma: Vec::new(),
            nucleo: std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    let x = PI * ((i as f64 - 4.) / 4. - (j as f64 - 17.));
                    if x == 0. {
                        1.
                    } else {
                        x.sin() / x * (0.5 + 0.5 * (x / 18.).cos())
                    }
                })
            }),
            buf: vec![Complex::default(); FFT],
        };
        for (z, &w) in a.buf.iter_mut().zip(&a.janela) {
            z.re = w;
        }
        a.autocorrelacao();
        a.norma = a.buf[..LAGS].iter().map(|x| x.re).collect();
        a
    }

    fn autocorrelacao(&mut self) {
        self.buf[JANELA..].fill(Complex::default());
        self.fft.process(&mut self.buf);
        for x in &mut self.buf {
            *x = Complex::from(x.norm_sqr());
        }
        self.inversa.process(&mut self.buf);
        let energia = self.buf[0].re.max(1e-12 * FFT as f64);
        for z in &mut self.buf[..LAGS] {
            z.re /= energia;
        }
    }

    fn quadro(&mut self, x: &[f64], pico: f64, teto: f64) -> Vec<Candidato> {
        let centro = JANELA / 2;
        let media =
            x[centro - PERIODO..centro + PERIODO].iter().sum::<f64>() / (2 * PERIODO) as f64;
        for ((z, &s), &w) in self.buf.iter_mut().zip(x).zip(&self.janela) {
            *z = Complex::from((s - media) * w);
        }
        let amplitude = self.buf[centro - PERIODO / 2..centro + PERIODO / 2]
            .iter()
            .map(|x| x.re.abs())
            .fold(0., f64::max)
            / pico;
        self.autocorrelacao();
        let r: [f64; LAGS] = std::array::from_fn(|i| self.buf[i].re / self.norma[i]);
        let mut picos: Vec<_> = (3..=PERIODO)
            .filter(|&i| r[i] > 0.225 && r[i] > r[i - 1] && r[i] >= r[i + 1])
            .collect();
        picos.sort_unstable_by(|&a, &b| r[b].total_cmp(&r[a]));
        let mut lista = vec![Candidato {
            hz: 0.,
            forca: 0.45 + (2. - amplitude / (0.03 / 1.45)).max(0.),
            anterior: 0,
        }];
        for k in picos.into_iter().take(14) {
            // Interpola em quartos de amostra, depois ajusta uma parábola no pico.
            let fino = self.nucleo.map(|pesos| {
                pesos
                    .iter()
                    .enumerate()
                    .map(|(j, w)| w * r[(k + j).abs_diff(17)])
                    .sum::<f64>()
            });
            let i = argmax(&fino).clamp(1, 7);
            let (a, b, c) = (fino[i - 1], fino[i], fino[i + 1]);
            let delta = (0.5 * (a - c) / (a - 2. * b + c).min(-1e-12)).clamp(-0.5, 0.5);
            let amp = b - 0.25 * (a - c) * delta;
            let hz = (TAXA as f64 / (k as f64 + (i as f64 - 4. + delta) / 4.)).max(60.);
            if hz < teto && amp > 0. {
                let forca = amp.min(1. / amp) - 0.01 * (teto / hz).log2();
                lista.push(Candidato {
                    hz,
                    forca,
                    anterior: 0,
                });
            }
        }
        lista
    }

    fn trecho(&mut self, som: &[f64], teto: f64) -> Option<[f64; 2]> {
        let duracao = som.len() as f64 * (1. / TAXA as f64);
        let n = ((duracao - 0.05) / 0.01).floor() as usize + 1;
        let primeiro = 0.5 * duracao - 0.5 * (n - 1) as f64 * 0.01;
        let media = som.iter().sum::<f64>() / som.len() as f64;
        let pico = som.iter().map(|s| (s - media).abs()).fold(1e-12, f64::max);
        let e: Vec<_> = som
            .as_chunks::<{ TAXA / 100 }>()
            .0
            .iter()
            .map(|q| rms(q))
            .collect();
        let mut energia = Vec::with_capacity(n);
        let mut caminho: Vec<Vec<Candidato>> = Vec::with_capacity(n);
        for i in 0..n {
            let t = primeiro + i as f64 * 0.01;
            let inicio =
                (((t - 0.025) * TAXA as f64).round_ties_even() as usize).min(som.len() - JANELA);
            energia.push(e[((t / 0.01) as usize).min(e.len() - 1)]);
            let mut lista = self.quadro(&som[inicio..inicio + JANELA], pico, teto);
            // Viterbi: penaliza saltos de oitava e transições entre voz e silêncio.
            if let Some(antes) = caminho.last() {
                for atual in &mut lista {
                    let (j, peso) = antes
                        .iter()
                        .enumerate()
                        .map(|(j, a)| {
                            let custo = match (atual.hz > 0., a.hz > 0.) {
                                (true, true) => 0.35 * (atual.hz / a.hz).log2().abs(),
                                (false, false) => 0.,
                                _ => 0.14,
                            };
                            (j, a.forca - custo)
                        })
                        .max_by(|x, y| x.1.total_cmp(&y.1))
                        .unwrap();
                    atual.anterior = j;
                    atual.forca += peso;
                }
            }
            caminho.push(lista);
        }
        let limiar = 0.1 * maximo(&energia);
        let mut j = caminho
            .last()?
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.forca.total_cmp(&b.1.forca))?
            .0;
        let mut notas = Vec::new();
        for (quadro, e) in caminho.iter().zip(energia).rev() {
            let c = quadro[j];
            if c.hz > 0. && e > limiar {
                notas.push(semitons(c.hz));
            }
            j = c.anterior;
        }
        (!notas.is_empty()).then(|| estatisticas(&notas, false))
    }
}

pub(super) fn medir(som: &[f64], teto: f64) -> Option<[f64; 2]> {
    let mut analise = Analise::nova();
    let (mut soma, mut n) = ([0.; 2], 0.);
    for s in som.chunks(6 * TAXA) {
        if s.len() >= TAXA * 3 / 2
            && let Some(stats) = analise.trecho(s, teto)
        {
            n += s.len() as f64;
            for i in 0..2 {
                soma[i] += stats[i] * s.len() as f64;
            }
        }
    }
    (n > 0.).then(|| soma.map(|x| x / n))
}
