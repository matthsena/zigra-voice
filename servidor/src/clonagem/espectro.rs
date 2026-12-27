//! Entrada Kaldi do codificador e inclinação espectral. Adaptação em Rust
//! de fbank.py e prosody.py do inno-kokoro 0.4.0 (Apache-2.0, ver LICENSE).
use super::*;

pub(super) fn mel(som: &[f64]) -> Vec<f32> {
    let mel = |hz: f64| 1127. * (hz / 700.).ln_1p();
    let passo = (mel(8000.) - mel(20.)) / 81.;
    let filtros: Vec<Vec<_>> = (0..80)
        .map(|i| {
            let centro = mel(20.) + (i + 1) as f64 * passo;
            (0..256)
                .filter_map(|k| {
                    let peso = 1. - (mel(k as f64 * 16000. / 512.) - centro).abs() / passo;
                    (peso > 0.).then_some((k, peso as f32 as f64))
                })
                .collect()
        })
        .collect();
    let janela: Vec<_> = (0..400)
        .map(|i| 0.54 - 0.46 * (2. * PI * i as f64 / 399.).cos())
        .collect();
    let fft = fourier(512)[0].clone();
    let mut buf = vec![Complex::default(); 512];
    let mut saida = Vec::new();
    let mut soma = [0.; 80];
    for quadro in som.windows(400).step_by(160) {
        let media = quadro.iter().map(|x| *x as f32 as f64).sum::<f64>() as f32 / 400.;
        let mut anterior = (quadro[0] as f32 - media) * 32768.;
        for (i, x) in quadro.iter().enumerate() {
            let atual = (*x as f32 - media) * 32768.;
            buf[i] = Complex::from((atual - 0.97 * anterior) as f64 * janela[i]);
            anterior = atual;
        }
        buf[400..].fill(Complex::default());
        fft.process(&mut buf);
        for (i, filtro) in filtros.iter().enumerate() {
            let energia = filtro
                .iter()
                .map(|&(k, p)| buf[k].norm_sqr() * p)
                .sum::<f64>();
            let valor = energia.max(f32::EPSILON as f64).ln();
            soma[i] += valor;
            saida.push(valor);
        }
    }
    let n = (saida.len() / 80) as f64;
    saida
        .into_iter()
        .enumerate()
        .map(|(i, x)| (x - soma[i % 80] / n) as f32)
        .collect()
}

/// Filtros triangulares da escala Slaney até `teto`, em 16 kHz: para cada faixa,
/// as posições e os pesos em uma transformada de `n` pontos.
pub(super) fn slaney(faixas: usize, n: usize, teto: f64) -> Vec<Vec<(usize, f64)>> {
    let quebra = 1000. / (200. / 3.);
    let passo = 6.4f64.ln() / 27.;
    let hz = |m: f64| {
        if m < quebra {
            m * 200. / 3.
        } else {
            1000. * ((m - quebra) * passo).exp()
        }
    };
    let maximo = quebra + (teto / 1000.).ln() / passo;
    let bordas: Vec<_> = (0..faixas + 2)
        .map(|i| hz(maximo * i as f64 / (faixas + 1) as f64))
        .collect();
    bordas
        .windows(3)
        .map(|b| {
            (0..=n / 2)
                .filter_map(|k| {
                    let f = k as f64 * 16000. / n as f64;
                    let peso = ((f - b[0]) / (b[1] - b[0])).min((b[2] - f) / (b[2] - b[1]));
                    (peso > 0.).then_some((k, peso * 2. / (b[2] - b[0])))
                })
                .collect()
        })
        .collect()
}

pub(super) fn inclinacao(som: &[f64]) -> f64 {
    let s = entrada::reamostrar(som, TAXA, 24000);
    let janela = hann(1024, 1024);
    let fft = fourier(1024)[0].clone();
    let mut buf = vec![Complex::default(); 1024];
    let mut pot = [0.; 171];
    let mut n = 0.;
    // STFT centrada com reflexão nas duas bordas.
    for centro in (0..=s.len()).step_by(256) {
        for i in 0..1024 {
            let j = (centro + i).abs_diff(512);
            let j = if j >= s.len() { 2 * s.len() - 2 - j } else { j };
            buf[i] = Complex::from(s[j] * janela[i]);
        }
        fft.process(&mut buf);
        for i in 13..=170 {
            pot[i] += buf[i].norm_sqr();
        }
        n += 1.;
    }
    // Regressão em dB por oitava entre 300 e 4000 Hz.
    let f = |k: usize| (k as f64 * 24000. / 1024.).log2();
    let centro = (13..=170).map(f).sum::<f64>() / 158.;
    let (mut xy, mut xx) = (0., 0.);
    for (i, y) in pot.iter().enumerate().skip(13) {
        let x = f(i) - centro;
        xy += x * 10. * (y / n + 1e-12).log10();
        xx += x * x;
    }
    xy / xx
}
