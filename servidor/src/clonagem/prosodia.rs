//! Adaptação em Rust de prosody.py do inno-kokoro 0.4.0 (Apache-2.0).
//! O estimador de ritmo e o rastreador suavizado são os usados no ajuste
//! das vozes de base; o ajuste fino usa outro rastreador, em tom.rs.
use super::*;

pub(super) fn ritmo(som: &[f64]) -> f64 {
    let mut energia = vec![0.];
    energia.extend(som.as_chunks::<{ TAXA / 100 }>().0.iter().map(|q| rms(q)));
    energia.push(0.);
    let e: Vec<f64> = energia
        .windows(3)
        .map(|w| w.iter().sum::<f64>() / 3.)
        .collect();
    let limiar = 0.05 * maximo(&e);
    let mut ultimo = None;
    let mut silabas = 0;
    for (i, x) in e.windows(3).enumerate() {
        if x[1] > limiar && x[1] > x[0] && x[1] >= x[2] {
            if ultimo.is_none_or(|j| i - j >= 8) {
                silabas += 1;
            }
            ultimo = Some(i);
        }
    }
    let duracao = e.iter().filter(|v| **v > limiar).count() as f64 / 100.;
    silabas as f64 / (duracao + 1e-9)
}

// Escolhe o menor submúltiplo com correlação próxima ao máximo.
fn fundamental(v: &[f64], inicio: usize, tol: f64) -> usize {
    let melhor = argmax(v);
    let mut indice = melhor;
    for k in 2..=4 {
        let centro = ((inicio + melhor) as f64 / k as f64).round_ties_even() as usize;
        if centro < inicio || v[melhor] <= 0. {
            continue;
        }
        let a = (centro - inicio).saturating_sub(1);
        let b = (centro - inicio + 2).min(v.len());
        let i = a + argmax(&v[a..b]);
        if v[i] >= tol * v[melhor] {
            indice = i;
        }
    }
    inicio + indice
}

pub(super) fn teto(som: &[f64]) -> f64 {
    const N: usize = 4096;
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(N);
    let inversa = planner.plan_fft_inverse(N);
    let janela = hann(N, N);
    let mut ceps = [0.; 267];
    let mut buf = vec![Complex::default(); N];
    let energia: Vec<_> = som.as_chunks::<N>().0.iter().map(|q| rms(q)).collect();
    let limite = quantil(&energia, 0.7);
    let mut n = 0;
    for (quadro, e) in som.as_chunks::<N>().0.iter().zip(energia) {
        if e <= limite {
            continue;
        }
        n += 1;
        for i in 0..N {
            buf[i] = Complex::from(quadro[i] * janela[i]);
        }
        fft.process(&mut buf);
        for x in &mut buf {
            *x = Complex::from((x.norm() + 1e-8).ln());
        }
        inversa.process(&mut buf);
        for (a, x) in ceps.iter_mut().zip(&buf) {
            *a += x.re / N as f64;
        }
    }
    let k = fundamental(&ceps[54..], 54, 0.25);
    if ceps[k] > 0.01 * n as f64 {
        (1.6 * 16000. / k as f64).min(400.)
    } else {
        400.
    }
}

fn periodos(som: &[f64], baixo: f64, alto: f64) -> Vec<usize> {
    // A correlação cruzada entre os primeiros 640 pontos e o quadro completo
    // é linear até o último atraso avaliado. O restante do buffer fica zerado.
    // O piso da segunda passada pode chegar a 39 Hz: 640 + 410 pontos.
    const N: usize = 1152;
    let inicio = (16000. / alto) as usize;
    let fim = (16000. / baixo) as usize;
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(N);
    let inversa = planner.plan_fft_inverse(N);
    let mut x = vec![Complex::default(); N];
    let mut y = x.clone();
    let mut e = [0.; N + 1];
    let mut corr = [0.; N - 640 + 1];
    let mut saida = vec![];
    for t in 0..som.len() / 320 {
        for i in 0..N {
            let s = som.get(t * 320 + i).copied().unwrap_or(0.);
            e[i + 1] = e[i] + s * s;
            y[i] = Complex::from(s);
        }
        x[..640].copy_from_slice(&y[..640]);
        x[640..].fill(Complex::default());
        fft.process(&mut x);
        fft.process(&mut y);
        for i in 0..N {
            y[i] *= x[i].conj();
        }
        inversa.process(&mut y);
        for i in inicio..=fim {
            let norma = (e[640] * (e[i + 640] - e[i])).sqrt().max(1e-8);
            corr[i] = y[i].re / (N as f64 * norma);
        }
        saida.push(fundamental(&corr[inicio..=fim], inicio, 0.9));
    }
    saida
}

pub(super) fn medir(som: &[f64], alto: f64) -> [f64; 2] {
    let e: Vec<_> = som.as_chunks::<320>().0.iter().map(|q| rms(q)).collect();
    let limiar = maximo(&e) * 0.1;
    let mut baixo = 60.;
    let mut notas = vec![];
    for _ in 0..2 {
        notas.clear();
        let p = periodos(som, baixo, alto);
        for (i, energia) in e.iter().enumerate() {
            if *energia <= limiar {
                continue;
            }
            let mut janela: [usize; 30] =
                std::array::from_fn(|j| p[(i + j).saturating_sub(15).min(p.len() - 1)]);
            let hz = 16000. / *janela.select_nth_unstable(14).1 as f64;
            if hz > baixo && hz < alto {
                notas.push(semitons(hz));
            }
        }
        if notas.is_empty() {
            return [0.; 2];
        }
        baixo = (65. * (quantil(&notas, 0.75) / 12.).exp2()).min(180.);
    }
    estatisticas(&notas, true)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mede_o_tom_de_vozes_graves_e_agudas() {
        for hz in [62., 75., 110., 180., 260., 350.] {
            // Harmônicos com amplitude modulada, como em uma fala sustentada.
            let som: Vec<_> = (0..16_000 * 4)
                .map(|i| {
                    let t = i as f64 / 16_000.;
                    let volume = 0.6 + 0.4 * (2. * PI * 3. * t).sin();
                    volume
                        * (1..8)
                            .map(|k| (2. * PI * hz * k as f64 * t).sin() / k as f64)
                            .sum::<f64>()
                })
                .collect();
            let [tom, desvio] = medir(&som, 400.);
            assert!((tom - semitons(hz)).abs() < 0.3, "{hz}: {tom}");
            assert!(desvio < 0.3, "{hz}: {desvio}");
        }
    }
}
