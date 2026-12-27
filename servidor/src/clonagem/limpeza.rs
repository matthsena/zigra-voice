//! Prepara a gravação para o modelo de voz: tira o ruído com o DPDFNet da CEVA
//! (Apache-2.0), encurta os silêncios e acerta o volume.
use super::*;

pub(super) const TAXA_LIMPA: usize = 48_000;
const JANELA: usize = 960;
const PASSO: usize = JANELA / 2;
const FAIXAS: usize = PASSO + 1;
/// O modelo devolve cada quadro com quatro de atraso.
const ATRASO: usize = 4 * PASSO;

/// Volume em dB a cada 10 ms.
fn niveis(som: &[f64]) -> Vec<f64> {
    volumes::<{ TAXA_LIMPA / 100 }>(som)
        .iter()
        .map(|v| 20. * (v + 1e-9).log10())
        .collect()
}
/// Leva a fala a -20 dB, sem estourar.
fn volume(som: &mut [f64]) {
    let niveis = niveis(som);
    let piso = quantil(&niveis, 0.95) - 20.;
    let fala: Vec<_> = niveis
        .iter()
        .filter(|n| **n > piso)
        .map(|n| 10f64.powf(n / 10.))
        .collect();
    let media = fala.iter().sum::<f64>() / fala.len().max(1) as f64;
    let pico = som.iter().fold(1e-9, |a: f64, x| a.max(x.abs()));
    let ganho = (0.1 / media.max(1e-9).sqrt()).min(0.97 / pico);
    for x in som {
        *x *= ganho;
    }
}
/// O modelo só aproveita os primeiros segundos: silêncio ali é desperdício.
fn encurtar(som: &[f64]) -> Vec<f64> {
    const QUADRO: usize = TAXA_LIMPA / 100;
    let niveis = niveis(som);
    let piso = quantil(&niveis, 0.95) - 25.;
    let mut saida = Vec::with_capacity(som.len());
    let mut pausa = 0;
    for (i, quadro) in som.as_chunks::<QUADRO>().0.iter().enumerate() {
        // Conserva 50 ms em volta da fala e no máximo 250 ms de cada pausa.
        let perto = &niveis[i.saturating_sub(5)..(i + 6).min(niveis.len())];
        pausa = if perto.iter().any(|n| *n > piso) {
            0
        } else {
            pausa + 1
        };
        if pausa <= 25 && !(saida.is_empty() && pausa > 0) {
            saida.extend_from_slice(quadro);
        }
    }
    saida
}

fn sem_ruido(som: &[f64], modelo: &Path) -> Result<Vec<f64>> {
    let mut rede = motor::sessao(modelo, false)?;
    let mut estado = vec![0f32; 56_436];
    {
        let dados = rede.metadata()?;
        let mut inicio = 0;
        for nome in ["erb_norm_init", "spec_norm_init"] {
            let lista = dados.custom(nome).context("Modelo de limpeza inesperado")?;
            for v in lista.split(',') {
                estado[inicio] = v.trim().parse()?;
                inicio += 1;
            }
        }
    }
    let mut estado = Tensor::from_array(([estado.len()], estado))?.into_dyn();
    let janela: Vec<_> = (0..JANELA)
        .map(|i| {
            let x = (PI * (i as f64 + 0.5) / JANELA as f64).sin();
            (PI / 2. * x * x).sin()
        })
        .collect();
    let [fft, inversa] = fourier(JANELA);
    let n = som.len();
    let mut saida = vec![0.; n + ATRASO + JANELA];
    let mut buf = vec![Complex::default(); JANELA];
    // STFT centrada, com reflexão no início e silêncio no fim.
    for inicio in (0..n + ATRASO + PASSO).step_by(PASSO) {
        for (i, b) in buf.iter_mut().enumerate() {
            let j = (inicio + i).abs_diff(PASSO);
            *b = Complex::from(som.get(j).copied().unwrap_or(0.) * janela[i]);
        }
        fft.process(&mut buf);
        let quadro: Vec<_> = buf[..FAIXAS]
            .iter()
            .flat_map(|c| [c.re as f32, c.im as f32])
            .collect();
        let quadro = Tensor::from_array(([1, 1, FAIXAS, 2], quadro))?;
        let mut limpo = rede.run(ort::inputs!["spec" => quadro, "state_in" => estado])?;
        {
            let (_, v) = limpo["spec_e"].try_extract_tensor::<f32>()?;
            for (i, [re, im]) in v.as_chunks::<2>().0.iter().enumerate() {
                let c = Complex::new(f64::from(*re), f64::from(*im));
                buf[i] = c;
                if i > 0 && i < PASSO {
                    buf[JANELA - i] = c.conj();
                }
            }
        }
        estado = limpo.remove("state_out").context("Estado ausente")?;
        inversa.process(&mut buf);
        for (i, b) in buf.iter().enumerate() {
            // Desconta a borda refletida e o atraso do modelo.
            if let Some(j) = (inicio + i).checked_sub(PASSO + ATRASO)
                && j < saida.len()
            {
                saida[j] += b.re * janela[i] / JANELA as f64;
            }
        }
    }
    saida.truncate(n);
    Ok(saida)
}

/// Fala limpa, em 48 kHz, e o quanto do som original foi mantido (de 0 a 1). `dir` guarda o modelo de limpeza.
pub(super) fn preparar(som: &[f64], dir: &Path) -> Result<(Vec<f64>, f64)> {
    let mut som = entrada::reamostrar(som, TAXA, TAXA_LIMPA);
    volume(&mut som);
    let niveis = niveis(&som);
    let distancia = quantil(&niveis, 0.95) - quantil(&niveis, 0.05);
    // A limpeza também apaga um pouco do timbre. Quanto menos ruído na
    // gravação, mais do som original permanece.
    let original = ((distancia - 33.) / 30.).clamp(0., 1.);
    if original < 1. {
        let limpo = sem_ruido(&som, &dir.join("dpdfnet2_48khz_hr.onnx"))?;
        for (x, l) in som.iter_mut().zip(limpo) {
            *x = original * *x + (1. - original) * l;
        }
    }
    let mut som = encurtar(&som);
    if som.len() < 3 * TAXA_LIMPA {
        return Err(recusar(
            "Encontrei menos de 3 segundos de fala nessa gravação. Grave de novo, mais perto do microfone.",
        ));
    }
    volume(&mut som);
    Ok((som, original))
}
