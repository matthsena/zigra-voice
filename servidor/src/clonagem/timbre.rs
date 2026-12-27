//! Ajusta o envelope espectral da fala gerada ao da gravação original.
//!
//! A limpeza de ruído e o próprio modelo mudam um pouco a distribuição da
//! energia entre as frequências ao longo do tempo. Aqui cada banda mel da fala
//! gerada é suavemente remapeada para a distribuição de energia da gravação
//! original, preservando a fase e o conteúdo da fala.
use super::*;

const NFFT: usize = 1024;
const PASSO: usize = 240;
pub const BANDAS: usize = 40;
pub const QUANTIS: usize = 129;
const PERCENTIL_ATIVO: f64 = 0.40;
const MAX_DB: f64 = 25.0;
const SIGMA: f64 = 2.0;
const PISO: f64 = 1e-10;
const ALFA_MAXIMO: f64 = 0.8;

/// Quanto ajustar uma fala gerada, conforme a limpeza mexeu na gravação (0 = nada).
pub fn forca(original: f64) -> f32 {
    (ALFA_MAXIMO * (1. - original).powi(2)) as f32
}

struct Analise {
    amostras: usize,
    quadros: usize,
    bins: usize,
    mag: Vec<f64>,
    fase: Vec<Complex<f64>>,
}

fn analisar(som: &[f64]) -> Analise {
    let janela = hann(NFFT, NFFT);
    let pad = NFFT / 2;
    let mut preenchido = vec![0.; som.len() + 2 * pad];
    preenchido[pad..pad + som.len()].copy_from_slice(som);
    let quadros = 1 + som.len() / PASSO;
    let bins = NFFT / 2 + 1;
    let fft = fourier(NFFT)[0].clone();
    let mut mag = vec![0.; quadros * bins];
    let mut fase = vec![Complex::default(); quadros * bins];
    let mut buf = vec![Complex::default(); NFFT];
    for q in 0..quadros {
        let inicio = q * PASSO;
        for i in 0..NFFT {
            buf[i] = Complex::from(preenchido[inicio + i] * janela[i]);
        }
        fft.process(&mut buf);
        for k in 0..bins {
            let c = buf[k];
            let m = c.norm();
            let d = m + 1e-12;
            mag[q * bins + k] = m;
            fase[q * bins + k] = Complex::new(c.re / d, c.im / d);
        }
    }
    Analise {
        amostras: som.len(),
        quadros,
        bins,
        mag,
        fase,
    }
}

impl Analise {
    /// Reconstrói o som depois de multiplicar cada bin pelo ganho dado.
    fn sintetizar(&self, ganho: impl Fn(usize, usize) -> f64) -> Vec<f64> {
        let janela = hann(NFFT, NFFT);
        let total = NFFT + (self.quadros - 1) * PASSO;
        let mut soma = vec![0.; total];
        let mut peso = vec![0.; total];
        let inversa = fourier(NFFT)[1].clone();
        let mut buf = vec![Complex::default(); NFFT];
        for q in 0..self.quadros {
            let inicio = q * PASSO;
            buf.fill(Complex::default());
            for k in 0..self.bins {
                let valor =
                    self.fase[q * self.bins + k] * (self.mag[q * self.bins + k] * ganho(q, k));
                buf[k] = valor;
                if k > 0 && k < NFFT / 2 {
                    buf[NFFT - k] = valor.conj();
                }
            }
            inversa.process(&mut buf);
            for i in 0..NFFT {
                let valor = buf[i].re / NFFT as f64;
                soma[inicio + i] += valor * janela[i];
                peso[inicio + i] += janela[i] * janela[i];
            }
        }
        let pad = NFFT / 2;
        (0..self.amostras)
            .map(|i| {
                let j = pad + i;
                if j < soma.len() {
                    soma[j] / peso[j].max(1e-12)
                } else {
                    0.
                }
            })
            .collect()
    }
}

/// Filtros triangulares na escala HTK e o centro de cada banda, em Hz.
fn filtros_mel() -> (Vec<Vec<(usize, f64)>>, Vec<f64>) {
    let taxa = audio::TAXA as f64;
    let para_mel = |hz: f64| 2595. * (1. + hz / 700.).log10();
    let para_hz = |m: f64| 700. * (10f64.powf(m / 2595.) - 1.);
    let (min, max) = (para_mel(20.), para_mel(8000.));
    let bordas: Vec<f64> = (0..BANDAS + 2)
        .map(|i| para_hz(min + (max - min) * i as f64 / (BANDAS + 1) as f64))
        .collect();
    let bins = NFFT / 2 + 1;
    let mut filtros = vec![vec![]; BANDAS];
    let mut centros = vec![0.; BANDAS];
    for k in 0..bins {
        let f = k as f64 * taxa / NFFT as f64;
        for (b, filtro) in filtros.iter_mut().enumerate() {
            let (a, c, d) = (bordas[b], bordas[b + 1], bordas[b + 2]);
            let peso = ((f - a) / (c - a)).min((d - f) / (d - c)).max(0.);
            if peso > 0. {
                filtro.push((k, peso));
                centros[b] += peso * f;
            }
        }
    }
    for (centro, filtro) in centros.iter_mut().zip(&filtros) {
        let total: f64 = filtro.iter().map(|(_, peso)| peso).sum();
        *centro /= total.max(1e-12);
    }
    (filtros, centros)
}

/// Logaritmo da energia mel de cada quadro, por banda e depois por quadro.
fn log_mel(a: &Analise, filtros: &[Vec<(usize, f64)>]) -> Vec<f64> {
    let n = a.quadros;
    let mut saida = vec![0.; BANDAS * n];
    for q in 0..n {
        let base = q * a.bins;
        for b in 0..BANDAS {
            let energia: f64 = filtros[b]
                .iter()
                .map(|&(k, peso)| peso * a.mag[base + k].powi(2))
                .sum();
            saida[b * n + q] = (energia + PISO).ln();
        }
    }
    saida
}

fn ativos(e: &[f64], n: usize) -> Vec<bool> {
    let medias: Vec<f64> = (0..n)
        .map(|q| (0..BANDAS).map(|b| e[b * n + q]).sum::<f64>() / BANDAS as f64)
        .collect();
    let corte = quantil(&medias, PERCENTIL_ATIVO);
    let ativos: Vec<bool> = medias.iter().map(|m| *m > corte).collect();
    if ativos.iter().any(|a| *a) {
        ativos
    } else {
        vec![true; n]
    }
}

fn quantis_ordenados(valores: &mut [f64]) -> Vec<f64> {
    valores.sort_unstable_by(f64::total_cmp);
    let ultimo = valores.len().saturating_sub(1);
    (0..QUANTIS)
        .map(|j| {
            if valores.is_empty() {
                return 0.;
            }
            let pos = j as f64 * ultimo as f64 / (QUANTIS - 1) as f64;
            let i = pos as usize;
            let a = valores[i];
            let b = valores[(i + 1).min(ultimo)];
            a + (b - a) * pos.fract()
        })
        .collect()
}

/// Interpolação linear com os extremos fixos, como numpy.interp.
fn interpolar(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    if xs.is_empty() || ys.is_empty() {
        return 0.;
    }
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[xs.len() - 1] {
        return ys[ys.len() - 1];
    }
    let mut lo = 0;
    let mut hi = xs.len() - 1;
    while hi - lo > 1 {
        let meio = (lo + hi) / 2;
        if xs[meio] <= x {
            lo = meio;
        } else {
            hi = meio;
        }
    }
    let dx = xs[hi] - xs[lo];
    if dx.abs() < 1e-12 {
        ys[lo]
    } else {
        let t = (x - xs[lo]) / dx;
        ys[lo] + (ys[hi] - ys[lo]) * t
    }
}

/// Suavização gaussiana no tempo, repetindo as bordas.
fn suavizar(corr: &mut [f64], n: usize) {
    let raio = (4. * SIGMA).ceil() as isize;
    let mut kernel = vec![0.; (2 * raio + 1) as usize];
    let mut total = 0.;
    for d in -raio..=raio {
        let w = (-0.5 * (d as f64 / SIGMA).powi(2)).exp();
        kernel[(d + raio) as usize] = w;
        total += w;
    }
    for w in &mut kernel {
        *w /= total;
    }
    let mut saida = vec![0.; corr.len()];
    for b in 0..BANDAS {
        for t in 0..n {
            let mut soma = 0.;
            for (j, w) in kernel.iter().enumerate() {
                let d = j as isize - raio;
                let idx = (t as isize + d).clamp(0, n as isize - 1) as usize;
                soma += corr[b * n + idx] * w;
            }
            saida[b * n + t] = soma;
        }
    }
    corr.copy_from_slice(&saida);
}

/// Perfil de energia por banda e por quantil da gravação original (44,1 kHz).
pub fn alvo(som: &[f64]) -> Vec<f32> {
    let em24 = entrada::reamostrar(som, TAXA, audio::TAXA);
    let a = analisar(&em24);
    let (filtros, _) = filtros_mel();
    let e = log_mel(&a, &filtros);
    let ativos = ativos(&e, a.quadros);
    let n = a.quadros;
    let mut saida = Vec::with_capacity(BANDAS * QUANTIS);
    for b in 0..BANDAS {
        let mut valores: Vec<f64> = (0..n)
            .filter(|&q| ativos[q])
            .map(|q| e[b * n + q])
            .collect();
        let qs = quantis_ordenados(&mut valores);
        saida.extend(qs.into_iter().map(|x| x as f32));
    }
    saida
}

/// Aplica o perfil de timbre à fala gerada, em 24 kHz.
pub fn equilibrar(fala: &[f32], alvo: &[f32], forca: f32) -> Result<Vec<f32>> {
    ensure!(
        alvo.len() == BANDAS * QUANTIS,
        "Perfil de timbre inesperado"
    );
    if fala.is_empty() || forca <= 0.001 {
        return Ok(fala.to_vec());
    }
    let som: Vec<f64> = fala.iter().map(|&x| x as f64).collect();
    let a = analisar(&som);
    let (filtros, centros) = filtros_mel();
    let e = log_mel(&a, &filtros);
    let n = a.quadros;
    let ativos = ativos(&e, n);
    let alvo_f64: Vec<f64> = alvo.iter().map(|&x| x as f64).collect();
    let limite = MAX_DB / (10. / std::f64::consts::LN_10);
    let mut corr = vec![0.; BANDAS * n];
    for b in 0..BANDAS {
        let mut valores: Vec<f64> = (0..n)
            .filter(|&q| ativos[q])
            .map(|q| e[b * n + q])
            .collect();
        let qg = quantis_ordenados(&mut valores);
        let qa = &alvo_f64[b * QUANTIS..(b + 1) * QUANTIS];
        for q in 0..n {
            let valor = e[b * n + q];
            let mapeado = interpolar(valor, &qg, qa);
            corr[b * n + q] = (f64::from(forca) * (mapeado - valor)).clamp(-limite, limite);
        }
    }
    suavizar(&mut corr, n);
    let mut interpolacao = vec![(0usize, 0usize, 0f64); a.bins];
    for (k, item) in interpolacao.iter_mut().enumerate() {
        let freq = k as f64 * audio::TAXA as f64 / NFFT as f64;
        if freq <= centros[0] {
            *item = (0, 0, 0.);
        } else if freq >= centros[BANDAS - 1] {
            *item = (BANDAS - 1, BANDAS - 1, 0.);
        } else {
            let mut i = 0;
            while i + 2 < BANDAS && centros[i + 1] < freq {
                i += 1;
            }
            let (lo, hi) = if centros[i] <= freq {
                (i, i + 1)
            } else {
                (i.saturating_sub(1), i)
            };
            let dx = centros[hi] - centros[lo];
            let peso = if dx.abs() < 1e-12 {
                0.
            } else {
                (freq - centros[lo]) / dx
            };
            *item = (lo, hi, peso);
        }
    }
    let saida = a.sintetizar(|q, k| {
        let (lo, hi, peso) = interpolacao[k];
        let valor = if lo == hi {
            corr[lo * n + q]
        } else {
            corr[lo * n + q] + (corr[hi * n + q] - corr[lo * n + q]) * peso
        };
        (0.5 * valor).exp()
    });
    Ok(saida.into_iter().map(|x| x as f32).collect())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fourier_reconstroi_o_som() {
        let som: Vec<f64> = (0..5000)
            .map(|i| (i as f64 * 0.05).sin() * 0.3 + 0.02)
            .collect();
        let analise = analisar(&som);
        let reconstruido = analise.sintetizar(|_, _| 1.0);
        assert_eq!(reconstruido.len(), som.len());
        let erro = reconstruido
            .iter()
            .zip(&som)
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        assert!(erro < 1e-6, "{erro}");
    }

    #[test]
    fn perfil_e_equilibrio_finitos() {
        let som: Vec<f64> = (0..44_100)
            .map(|i| (2. * PI * 220. * i as f64 / 44_100.).sin() * 0.2)
            .collect();
        let perfil = alvo(&som);
        assert_eq!(perfil.len(), BANDAS * QUANTIS);
        assert!(perfil.iter().all(|x| x.is_finite()));
        let fala: Vec<f32> = (0..12_000)
            .map(|i| ((i as f64 * 0.03).sin() * 0.2) as f32)
            .collect();
        let saida = equilibrar(&fala, &perfil, 0.8).unwrap();
        assert_eq!(saida.len(), fala.len());
        assert!(saida.iter().all(|x| x.is_finite()));
    }
}
