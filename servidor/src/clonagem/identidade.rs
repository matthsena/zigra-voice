//! Descreve uma voz para o Chatterbox: quem fala, como fala e com que som.
//! Adaptação em Rust do codificador de voz e do perceiver da Resemble AI (MIT).
use super::*;
use half::f16;
use replica::{CONDICAO, Identidade, LARGURA, conversao};

type Pesos = HashMap<String, Vec<f32>>;

fn pesos(arquivo: &Path) -> Result<Pesos> {
    let bytes = fs::read(arquivo)?;
    SafeTensors::deserialize(&bytes)?
        .iter()
        .map(|(nome, t)| {
            let v = match t.dtype() {
                Dtype::F32 => vozes::decimais(t.data()),
                Dtype::F16 => {
                    let pares = t.data().as_chunks::<2>().0.iter();
                    pares.map(|b| f16::from_le_bytes(*b).to_f32()).collect()
                }
                _ => anyhow::bail!("Formato inesperado em {nome}"),
            };
            Ok((nome.to_owned(), v))
        })
        .collect()
}

fn escalar(a: &[f32], b: &[f32]) -> f32 {
    let ((a, resto_a), (b, resto_b)) = (a.as_chunks::<16>(), b.as_chunks::<16>());
    let mut soma = [0f32; 16];
    for (x, y) in a.iter().zip(b) {
        for i in 0..16 {
            soma[i] += x[i] * y[i];
        }
    }
    let resto = resto_a.iter().zip(resto_b).map(|(x, y)| x * y);
    soma.into_iter().chain(resto).sum()
}
/// Multiplica cada linha de `x` pela matriz e soma o viés.
fn linear(x: &[f32], [matriz, vies]: [&[f32]; 2]) -> Vec<f32> {
    let n = matriz.len() / vies.len();
    let linhas = x.chunks_exact(n);
    let saida = linhas.flat_map(|l| {
        let colunas = matriz.chunks_exact(n).zip(vies);
        colunas.map(|(m, v)| escalar(l, m) + v)
    });
    saida.collect()
}
fn normalizar(v: &mut [f32]) {
    let norma = escalar(v, v).sqrt().max(1e-12);
    for x in v {
        *x /= norma;
    }
}

/// Espectro mel da escala Slaney, em 16 kHz: 40 faixas a cada 10 ms.
fn mel(som: &[f64]) -> Vec<f32> {
    const N: usize = 400;
    let quebra = 1000. / (200. / 3.);
    let passo = 6.4f64.ln() / 27.;
    let hz = |m: f64| {
        if m < quebra {
            m * 200. / 3.
        } else {
            1000. * ((m - quebra) * passo).exp()
        }
    };
    let maximo = quebra + 8f64.ln() / passo;
    let bordas: Vec<_> = (0..42).map(|i| hz(maximo * i as f64 / 41.)).collect();
    let filtros: Vec<Vec<_>> = bordas
        .windows(3)
        .map(|b| {
            (0..=N / 2)
                .filter_map(|k| {
                    let f = k as f64 * 40.;
                    let peso = ((f - b[0]) / (b[1] - b[0])).min((b[2] - f) / (b[2] - b[1]));
                    (peso > 0.).then_some((k, peso * 2. / (b[2] - b[0])))
                })
                .collect()
        })
        .collect();
    let janela = hann(N, N);
    let fft = fourier(N)[0].clone();
    let mut buf = vec![Complex::default(); N];
    let mut saida = vec![];
    for centro in (0..=som.len()).step_by(160) {
        for (i, b) in buf.iter_mut().enumerate() {
            let j = (centro + i).abs_diff(N / 2);
            let j = if j >= som.len() {
                2 * som.len() - 2 - j
            } else {
                j
            };
            *b = Complex::from(som[j] * janela[i]);
        }
        fft.process(&mut buf);
        saida.extend(
            filtros
                .iter()
                .map(|f| f.iter().map(|&(k, p)| buf[k].norm_sqr() * p).sum::<f64>() as f32),
        );
    }
    saida
}

/// Último estado de uma rede LSTM de três camadas, projetado e normalizado.
fn resumir(quadros: &[f32], p: &Pesos) -> Vec<f32> {
    const N: usize = 256;
    let mut entrada = quadros.to_vec();
    for camada in 0..3 {
        let peso = |nome: &str| &p[&format!("lstm.{nome}_l{camada}")][..];
        let de_fora = [peso("weight_ih"), peso("bias_ih")];
        let de_dentro = [peso("weight_hh"), peso("bias_hh")];
        let largura = de_fora[0].len() / (4 * N);
        let (mut h, mut c) = (vec![0f32; N], vec![0f32; N]);
        let mut saida = Vec::with_capacity(entrada.len() / largura * N);
        for quadro in entrada.chunks_exact(largura) {
            let portas: Vec<_> = linear(quadro, de_fora)
                .into_iter()
                .zip(linear(&h, de_dentro))
                .map(|(a, b)| a + b)
                .collect();
            let sigmoide = |x: f32| 1. / (1. + (-x).exp());
            for i in 0..N {
                c[i] =
                    sigmoide(portas[N + i]) * c[i] + sigmoide(portas[i]) * portas[2 * N + i].tanh();
                h[i] = sigmoide(portas[3 * N + i]) * c[i].tanh();
            }
            saida.extend_from_slice(&h);
        }
        entrada = saida;
    }
    let ultimo = &entrada[entrada.len() - N..];
    let mut v = linear(ultimo, [&p["proj.weight"], &p["proj.bias"]]);
    for x in &mut v {
        *x = x.max(0.);
    }
    normalizar(&mut v);
    v
}
/// Vetor de 256 posições que distingue uma pessoa de outra.
fn reconhecer(som: &[f64], p: &Pesos) -> Vec<f32> {
    const QUADROS: usize = 160;
    const PASSO: usize = 77;
    let mut mel = mel(som);
    let n = (mel.len() / 40 + PASSO).saturating_sub(QUADROS);
    let (mut partes, resto) = (n / PASSO, n % PASSO);
    if partes == 0 || (resto + QUADROS - PASSO) as f64 >= 0.8 * QUADROS as f64 {
        partes += 1;
    }
    mel.resize((QUADROS + PASSO * (partes - 1)) * 40, 0.);
    let trechos: Vec<_> = (0..partes)
        .map(|i| &mel[i * PASSO * 40..][..QUADROS * 40])
        .collect();
    let mut media = vec![0f32; 256];
    thread::scope(|s| {
        let lotes = trechos.chunks(partes.div_ceil(4));
        let tarefas: Vec<_> = lotes
            .map(|l| s.spawn(move || l.iter().map(|t| resumir(t, p)).collect::<Vec<_>>()))
            .collect();
        for v in tarefas.into_iter().flat_map(|t| t.join().unwrap()) {
            for (m, x) in media.iter_mut().zip(v) {
                *m += x;
            }
        }
    });
    normalizar(&mut media);
    media
}

fn linhas(x: &[f32]) -> impl Iterator<Item = &[f32; LARGURA]> {
    x.as_chunks().0.iter()
}
/// Resume a fala de referência em 32 vetores, por atenção.
fn perceber(fala: &[f32], p: &Pesos) -> Vec<f32> {
    const CABECAS: usize = 4;
    const N: usize = LARGURA / CABECAS;
    let peso = |nome: &str| &p[&format!("cond_enc.perceiver.{nome}")][..];
    let camada = |nome: &str| {
        [
            peso(&format!("attn.{nome}.weight")),
            peso(&format!("attn.{nome}.bias")),
        ]
    };
    let [ganho, vies] = camada("norm");
    let norma = |x: &[f32]| -> Vec<f32> {
        linhas(x)
            .flat_map(|l| {
                let media = l.iter().sum::<f32>() / LARGURA as f32;
                let var = l.iter().map(|x| (x - media).powi(2)).sum::<f32>() / LARGURA as f32;
                let escala = (var + 1e-5).sqrt();
                let ajuste = ganho.iter().zip(vies);
                l.iter()
                    .zip(ajuste)
                    .map(move |(x, (g, v))| (x - media) / escala * g + v)
            })
            .collect()
    };
    let atencao = |x: &[f32], fonte: &[f32]| -> Vec<f32> {
        let fonte = norma(fonte);
        let q = linear(&norma(x), camada("to_q"));
        let k = linear(&fonte, camada("to_k"));
        let v = linear(&fonte, camada("to_v"));
        let mut juncao = vec![0f32; x.len()];
        for (consulta, saida) in linhas(&q).zip(juncao.as_chunks_mut::<LARGURA>().0) {
            for c in 0..CABECAS {
                let faixa = c * N..(c + 1) * N;
                let notas: Vec<_> = linhas(&k)
                    .map(|k| {
                        escalar(&consulta[faixa.clone()], &k[faixa.clone()]) / (N as f32).sqrt()
                    })
                    .collect();
                let maior = notas.iter().copied().fold(f32::MIN, f32::max);
                let notas: Vec<_> = notas.iter().map(|n| (n - maior).exp()).collect();
                let total: f32 = notas.iter().sum();
                for (nota, v) in notas.iter().zip(linhas(&v)) {
                    for (s, v) in saida[faixa.clone()].iter_mut().zip(&v[faixa.clone()]) {
                        *s += nota / total * v;
                    }
                }
            }
        }
        let novo = linear(&juncao, camada("proj_out"));
        x.iter().zip(novo).map(|(a, b)| a + b).collect()
    };
    let resumo = atencao(peso("pre_attention_query"), fala);
    atencao(&resumo, &resumo)
}

/// `som` é a gravação em 44,1 kHz, como guardada com a voz.
pub(super) fn criar(som: &[f64], dir: &Path) -> Result<Identidade> {
    let limpo = limpeza::preparar(som, &dir.join("dpdfnet2_48khz_hr.onnx"))?;
    if limpo.len() < 3 * limpeza::TAXA_LIMPA {
        return Err(recusar(
            "Encontrei menos de 3 segundos de fala nessa gravação. Grave de novo, mais perto do microfone.",
        ));
    }
    let em = |taxa| entrada::reamostrar(&limpo, limpeza::TAXA_LIMPA, taxa);
    let quem = reconhecer(&em(16_000), &pesos(&dir.join("ve.safetensors"))?);
    let referencia: Vec<_> = em(audio::TAXA)
        .into_iter()
        .take(10 * audio::TAXA)
        .map(|x| x as f32)
        .collect();
    let mut rede = motor::sessao(&dir.join(conversao::CODIFICADOR), false)?;
    let saida = rede.run(ort::inputs![
        "audio_values" => Tensor::from_array(([1, referencia.len()], referencia))?
    ])?;
    let decimais = |nome: &str| -> Result<Vec<f32>> {
        Ok(saida[nome].try_extract_tensor::<f32>()?.1.to_vec())
    };
    let mut tokens = saida["audio_tokens"]
        .try_extract_tensor::<i64>()?
        .1
        .to_vec();
    let mut mel = decimais("speaker_features")?;
    // Dois quadros de espectro por símbolo de fala.
    let n = tokens.len().min(mel.len() / 160);
    tokens.truncate(n);
    mel.truncate(n * 160);

    let p = pesos(&dir.join(conversao::TABELAS))?;
    let linha = |nome: &str, i: usize| p[nome][i * LARGURA..][..LARGURA].iter();
    let fala: Vec<_> = tokens
        .iter()
        .take(150)
        .enumerate()
        .flat_map(|(i, t)| {
            linha("speech_emb.weight", *t as usize)
                .zip(linha("speech_pos_emb.emb.weight", i))
                .map(|(a, b)| a + b)
        })
        .collect();
    let mut condicao = linear(
        &quem,
        [&p["cond_enc.spkr_enc.weight"], &p["cond_enc.spkr_enc.bias"]],
    );
    condicao.extend(perceber(&fala, &p));
    // Expressão média, na escala do modelo.
    condicao.extend(p["cond_enc.emotion_adv_fc.weight"].iter().map(|x| x * 0.5));
    ensure!(
        condicao.len() == CONDICAO * LARGURA && condicao.iter().all(|x| x.is_finite()),
        "Identidade inesperada"
    );
    Ok(Identidade {
        condicao,
        tokens,
        mel,
        timbre: decimais("speaker_embeddings")?,
    })
}
