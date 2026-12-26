use super::*;
use symphonia::core::{
    codecs::{audio::AudioDecoderOptions, registry::CodecRegistry},
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

// Só o arquivo enviado é acessível ao demultiplexador, sem URLs ou playlists.
fn decodificar(arquivo: &Path) -> Result<Vec<f64>> {
    let fonte = MediaSourceStream::new(Box::new(fs::File::open(arquivo)?), Default::default());
    let mut formato = symphonia::default::get_probe().probe(
        &Hint::new(),
        fonte,
        Default::default(),
        Default::default(),
    )?;
    let faixa = formato
        .default_track(TrackType::Audio)
        .context("Falta a faixa de áudio")?;
    let id = faixa.id;
    let codec = faixa
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .context("Codec ausente")?
        .clone();
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder::<symphonia_opus::OpusDecoder>();
    // Sem o corte pela duração anunciada: em um MP3 emendado, ela é só a da primeira parte.
    let opcoes = AudioDecoderOptions::default().gapless(false);
    let mut leitor = codecs.make_audio_decoder(&codec, &opcoes)?;
    let mut samples = Vec::<f32>::new();
    let mut parte = Vec::new();
    let mut som = Vec::new();
    let mut taxa = 0;
    loop {
        // Um envio cortado no fim ainda serve se já houver som.
        let pacote = match formato.next_packet() {
            Ok(Some(p)) => p,
            Err(e) if som.is_empty() && parte.is_empty() => return Err(e.into()),
            _ => break,
        };
        if pacote.track_id != id {
            continue;
        }
        // Partes emendadas podem ter outra taxa ou outros canais: tenta de novo do zero.
        if leitor.decode(&pacote).is_err() {
            leitor = codecs.make_audio_decoder(&codec, &opcoes)?;
            if leitor.decode(&pacote).is_err() {
                continue;
            }
        }
        let dados = leitor.last_decoded();
        let canais = dados.spec().channels().count();
        let hz = dados.spec().rate() as usize;
        ensure!((1..=32).contains(&canais) && (4000..=192000).contains(&hz));
        if taxa != hz && !parte.is_empty() {
            som.extend(reamostrar(&parte, taxa, TAXA));
            parte.clear();
        }
        taxa = hz;
        samples.resize(dados.samples_interleaved(), 0.);
        dados.copy_to_slice_interleaved(&mut samples);
        let inicio = parte.len();
        parte.extend(
            samples
                .chunks_exact(canais)
                .map(|v| v.iter().map(|x| *x as f64).sum::<f64>() / canais as f64),
        );
        ensure!(parte[inicio..].iter().all(|x| x.is_finite()));
        if inicio == 0 && som.is_empty() && rms(&parte) < 0.001 {
            parte.clear();
        }
        if som.len() + parte.len() * TAXA / taxa >= 60 * TAXA {
            break;
        }
    }
    if !parte.is_empty() {
        som.extend(reamostrar(&parte, taxa, TAXA));
    }
    som.truncate(60 * TAXA);
    Ok(som)
}

pub(super) fn referencia(arquivo: &Path) -> Result<Vec<f64>> {
    let mut som = decodificar(arquivo).map_err(|e| {
        eprintln!("Decodificação: {e:#}");
        anyhow::anyhow!("Não consegui ler esse áudio. Tente um arquivo MP3, WAV, WebM ou M4A.")
    })?;
    let volumes: Vec<_> = som.chunks(TAXA / 10).map(rms).collect();
    let limite = (0.05 * quantil(&volumes, 0.90)).max(0.001);
    let mut altos = volumes.iter().enumerate().filter(|(_, v)| **v >= limite);
    let (primeiro, _) = altos
        .next()
        .context("A gravação está quase muda. Confira o microfone.")?;
    som.drain(..primeiro.saturating_sub(1) * (TAXA / 10));
    ensure!(
        som.len() >= TAXA * 495 / 100 && altos.count() + 1 >= 25,
        "Envie pelo menos 5 segundos de fala sem música de fundo."
    );
    let pico = som.iter().fold(1f64, |a, x| a.max(x.abs()));
    for x in &mut som {
        *x = (*x / pico) as f32 as f64;
    }
    Ok(som)
}

// Filtro FIR polifásico de fase zero, janela de Kaiser (beta 5). A largura
// acompanha a menor das duas taxas para evitar aliasing ao reduzir a frequência.
fn i0(x: f64) -> f64 {
    let (mut soma, mut v) = (1., 1.);
    for k in 1..=18 {
        v *= (x / (2. * k as f64)).powi(2);
        soma += v;
    }
    soma
}
pub(super) fn reamostrar(som: &[f64], origem: usize, destino: usize) -> Vec<f64> {
    if origem == destino {
        return som.to_vec();
    }
    let (mut a, mut b) = (origem, destino);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (up, down) = (destino / a, origem / a);
    let maior = up.max(down);
    let metade = 10 * maior;
    let mut filtro: Vec<_> = (0..=2 * metade)
        .map(|i| {
            let x = i as f64 - metade as f64;
            let ang = PI * x / maior as f64;
            let janela = i0(5. * (1. - (x / metade as f64).powi(2)).sqrt());
            if i == metade {
                janela
            } else {
                janela * ang.sin() / ang
            }
        })
        .collect();
    let escala = up as f64 / filtro.iter().sum::<f64>();
    for x in &mut filtro {
        *x *= escala;
    }
    (0..(som.len() * up).div_ceil(down))
        .map(|j| {
            let t = j * down;
            let inicio = t.saturating_sub(metade).div_ceil(up);
            let fim = ((t + metade) / up + 1).min(som.len());
            let k = inicio * up + metade - t;
            som[inicio..fim]
                .iter()
                .zip(filtro[k..].iter().step_by(up))
                .map(|(x, f)| x * f)
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn filtro_antialias() {
        let tom = |hz: f64| {
            (0..TAXA)
                .map(|i| (2. * PI * hz * i as f64 / TAXA as f64).sin())
                .collect::<Vec<_>>()
        };
        let sinal = reamostrar(&tom(500.), TAXA, 16000);
        assert_eq!(sinal.len(), 16000);
        assert!((rms(&sinal) - 0.707).abs() < 0.002);
        assert!(rms(&reamostrar(&tom(12000.), TAXA, 16000)) < 0.005);
    }
}
