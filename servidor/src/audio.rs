use super::*;
use axum::body::Body;
use banco::Pedido;
use mp3lame_encoder as lame;
use parking_lot::Condvar;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    time::Instant,
};
use tokio::sync::mpsc as canal;
use tokio_stream::wrappers::ReceiverStream;

pub const TAXA: usize = 24_000;
const INTERVALO: usize = 14_400;
/// Tamanho do cabeçalho WAV.
const CABECALHO: u64 = 44;
pub fn caminho(s: &App, id: &str) -> PathBuf {
    s.dados.join("falas").join(format!("{id}.wav"))
}
pub async fn arquivo(path: PathBuf, req: Request) -> Api<Response> {
    let mut res = ServeFile::new(path)
        .try_call(req)
        .await
        .context("Leitura do áudio")?
        .into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    Ok(res)
}
pub fn cabecalho(bytes: u64, taxa: usize) -> Result<Vec<u8>> {
    let bytes = u32::try_from(bytes).context("WAV acima de 4 GB")?;
    let mut b = b"RIFF".to_vec();
    b.extend(
        bytes
            .checked_add(36)
            .context("WAV acima de 4 GB")?
            .to_le_bytes(),
    );
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend((taxa as u32).to_le_bytes());
    b.extend((taxa as u32 * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(bytes.to_le_bytes());
    Ok(b)
}
pub fn pcm(som: &[i16]) -> Vec<u8> {
    som.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// De decimais entre -1 e 1 para 16 bits.
pub fn em_i16(som: &[f32]) -> Vec<i16> {
    som.iter()
        .map(|x| (x.clamp(-1., 1.) * 32767.) as i16)
        .collect()
}
pub fn amostras(pcm: &[u8]) -> Vec<i16> {
    let pares = pcm.as_chunks::<2>().0;
    pares.iter().map(|x| i16::from_le_bytes(*x)).collect()
}
/// Abre um WAV gerado aqui, já no início das amostras.
fn abrir_som(path: &std::path::Path) -> Result<fs::File> {
    let mut f = fs::File::open(path)?;
    f.seek(SeekFrom::Start(CABECALHO))?;
    Ok(f)
}

#[derive(Default)]
struct Estado {
    bytes: u64,
    fim: bool,
    cancelada: bool,
}
#[derive(Default)]
pub struct Progresso {
    estado: Mutex<Estado>,
    mudou: Condvar,
}
impl Progresso {
    pub fn finalizar(&self, cancelada: bool) {
        let mut e = self.estado.lock();
        e.cancelada = cancelada;
        e.fim = true;
        self.mudou.notify_all();
    }
    fn acompanhar(&self, p: PathBuf, out: &mut Saida) -> Result<()> {
        let mut lidos = 0;
        let mut arquivo = None;
        loop {
            let mut e = self.estado.lock();
            while !e.fim && lidos == e.bytes {
                self.mudou.wait_for(&mut e, Duration::from_secs(1));
                if out.tx.is_closed() {
                    return Ok(());
                }
            }
            if e.cancelada || lidos == e.bytes {
                return Ok(());
            }
            let mut faltam = e.bytes - lidos;
            drop(e);
            if arquivo.is_none() {
                arquivo = Some(abrir_som(&p)?);
            }
            while faltam > 0 {
                let n = faltam.min(48_000);
                let mut b = vec![0; n as usize];
                arquivo.as_mut().unwrap().read_exact(&mut b)?;
                out.bytes(b)?;
                lidos += n;
                faltam -= n;
            }
        }
    }
}
fn picos(v: &[u16]) -> Vec<f32> {
    let maior = (*v.iter().max().unwrap_or(&0)).max(327) as f32;
    let n = v.len().min(160);
    (0..n)
        .map(|i| {
            let pico = *v[i * v.len() / n..(i + 1) * v.len() / n]
                .iter()
                .max()
                .unwrap() as f32;
            (pico * 1000. / maior).round() / 1000.
        })
        .collect()
}
pub fn produzir(s: &App, id: &str) {
    let Some(progresso) = s.ao_vivo.lock().get(id).cloned() else {
        return;
    };
    let inicio = Instant::now();
    let path = caminho(s, id);
    let criar = || -> Result<()> {
        let f = banco::exigir(s, id)?;
        let voz = vozes::preparar(s, &f.pedido)?;
        let mut arquivo = fs::File::create(&path)?;
        arquivo.write_all(&cabecalho(0, TAXA)?)?;
        let mut volumes = vec![];
        let mut total = 0u64;
        let mut escrever = |som: &[i16]| -> Result<()> {
            if progresso.estado.lock().cancelada {
                anyhow::bail!("Cancelada")
            }
            arquivo.write_all(&pcm(som))?;
            total += som.len() as u64 * 2;
            volumes.extend(
                som.chunks(TAXA / 20)
                    .map(|b| b.iter().map(|x| x.unsigned_abs()).max().unwrap()),
            );
            progresso.estado.lock().bytes = total;
            progresso.mudou.notify_all();
            s.db.lock().execute(
                "UPDATE geracoes SET duracao=?,picos=? WHERE id=?",
                params![
                    total as f64 / 48000.,
                    serde_json::to_string(&picos(&volumes))?,
                    id
                ],
            )?;
            Ok(())
        };
        s.motor.sintetizar(&f.pedido, &voz, &mut escrever)?;
        if progresso.estado.lock().bytes == 0 && f.origem == "estudio" {
            escrever(&[0; 7200])?
        }
        anyhow::ensure!(total > 0, "Não há nada para falar nesse texto.");
        arquivo.rewind()?;
        arquivo.write_all(&cabecalho(total, TAXA)?)?;
        s.db.lock().execute(
            "UPDATE geracoes SET estado='pronta',demora=? WHERE id=?",
            params![inicio.elapsed().as_secs_f64(), id],
        )?;
        Ok(())
    };
    if let Err(e) = criar() {
        let _ = fs::remove_file(path);
        let _ = s.db.lock().execute(
            "UPDATE geracoes SET estado='erro',erro=? WHERE id=?",
            params![e.to_string(), id],
        );
        if !progresso.estado.lock().cancelada {
            eprintln!("Síntese: {e:#}")
        }
    }
    if let Some(p) = s.ao_vivo.lock().remove(id) {
        p.finalizar(false)
    }
}
use rusqlite::params;

fn encoder() -> Result<lame::Encoder> {
    Ok(lame::Builder::new()
        .context("LAME")?
        .with_num_channels(1)?
        .with_sample_rate(TAXA as u32)?
        .with_brate(lame::Bitrate::Kbps128)?
        .with_quality(lame::Quality::NearBest)?
        .with_to_write_vbr_tag(false)?
        .build()?)
}
fn mp3(enc: &mut lame::Encoder, som: &[i16]) -> Result<Vec<u8>> {
    let mut v = Vec::with_capacity(lame::max_required_buffer_size(som.len()));
    if som.is_empty() {
        enc.flush_to_vec::<lame::FlushGap>(&mut v)?;
    } else {
        enc.encode_to_vec(lame::MonoPcm(som), &mut v)?;
    }
    Ok(v)
}
type Bloco = std::io::Result<Vec<u8>>;
struct Saida {
    tx: canal::Sender<Bloco>,
    enc: Option<lame::Encoder>,
    iniciou: bool,
}
impl Saida {
    fn enviar(&mut self, v: Vec<u8>) -> Result<()> {
        if !v.is_empty() {
            self.tx
                .blocking_send(Ok(v))
                .map_err(|_| anyhow::anyhow!("Conexão encerrada"))?;
            self.iniciou = true
        }
        Ok(())
    }
    fn bytes(&mut self, v: Vec<u8>) -> Result<()> {
        if let Some(e) = &mut self.enc {
            let b = mp3(e, &amostras(&v))?;
            self.enviar(b)
        } else {
            self.enviar(v)
        }
    }
    fn ler(&mut self, f: &mut fs::File) -> Result<()> {
        let mut buf = [0; 48_000];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            self.bytes(buf[..n].to_vec())?
        }
    }
}
fn anexo(res: &mut Response, nome: &str, formato: &str) {
    let nome: String = nome
        .chars()
        .take(60)
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let nome = percent_encoding::utf8_percent_encode(&nome, percent_encoding::NON_ALPHANUMERIC);
    let valor = format!("attachment; filename*=UTF-8''{nome}.{formato}");
    res.headers_mut()
        .insert(header::CONTENT_DISPOSITION, valor.parse().unwrap());
}
// O canal limitado aplica contrapressão: um livro não precisa caber na memória.
async fn transmitir(
    formato: &str,
    nome: Option<&str>,
    op: impl FnOnce(&mut Saida) -> Result<()> + Send + 'static,
) -> Api<Response> {
    let mime = match formato {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pcm" => "audio/pcm",
        _ => return Err(recusar("Formato inválido.").into()),
    };
    let (tx, mut rx) = canal::channel(4);
    tokio::task::spawn_blocking(move || {
        let iniciar = || -> Result<()> {
            let mut saida = Saida {
                tx: tx.clone(),
                enc: if mime == "audio/mpeg" {
                    Some(encoder()?)
                } else {
                    None
                },
                iniciou: false,
            };
            op(&mut saida)?;
            if saida.iniciou
                && let Some(e) = &mut saida.enc
            {
                let b = mp3(e, &[])?;
                saida.enviar(b)?
            }
            Ok(())
        };
        if let Err(e) = iniciar() {
            let _ = tx.blocking_send(Err(std::io::Error::other(e)));
        }
    });
    use tokio_stream::StreamExt;
    let primeiro = rx
        .recv()
        .await
        .transpose()
        .context("Falha ao gerar áudio")?;
    let stream = tokio_stream::iter(primeiro.map(Ok)).chain(ReceiverStream::new(rx));
    let mut r = ([(header::CONTENT_TYPE, mime)], Body::from_stream(stream)).into_response();
    if let Some(n) = nome {
        anexo(&mut r, n, formato)
    }
    Ok(r)
}
pub async fn exportar(paths: Vec<PathBuf>, formato: &str, nome: Option<&str>) -> Api<Response> {
    if !matches!(formato, "wav" | "mp3") {
        return Err(recusar("Escolha WAV ou MP3.").into());
    }
    let wav = formato == "wav";
    transmitir(formato, nome, move |out| {
        if wav {
            let mut bytes = (paths.len() - 1) as u64 * INTERVALO as u64 * 2;
            for p in &paths {
                bytes += fs::metadata(p)?
                    .len()
                    .checked_sub(CABECALHO)
                    .context("Arquivo inválido")?;
            }
            out.enviar(cabecalho(bytes, TAXA)?)?;
        }
        for (i, p) in paths.iter().enumerate() {
            if i > 0 {
                out.bytes(vec![0; INTERVALO * 2])?
            }
            out.ler(&mut abrir_som(p)?)?;
        }
        Ok(())
    })
    .await
}
#[derive(Deserialize)]
pub struct Formato {
    pub formato: Option<String>,
    #[serde(default)]
    anexo: bool,
}
pub async fn baixar(
    State(s): State<App>,
    Path(id): Path<String>,
    Query(q): Query<Formato>,
    req: Request,
) -> Api<Response> {
    let path = caminho(&s, &id);
    let f = bloquear(move || banco::exigir(&s, &id)).await?;
    if f.estado != "pronta" || !path.is_file() {
        return Err(conflito("Áudio indisponível.").into());
    }
    let nome = q.anexo.then(|| {
        format!(
            "{} {}",
            f.voz_nome,
            f.pedido.texto.chars().take(40).collect::<String>()
        )
    });
    let formato = q.formato.as_deref().unwrap_or("wav");
    if formato == "wav" {
        let mut r = arquivo(path, req).await?;
        if let Some(n) = nome {
            anexo(&mut r, &n, "wav")
        }
        Ok(r)
    } else {
        exportar(vec![path], formato, nome.as_deref()).await
    }
}
pub async fn ouvir(State(s): State<App>, Path(id): Path<String>) -> Api<Response> {
    let p = caminho(&s, &id);
    let progresso = s.ao_vivo.lock().get(&id).cloned();
    if let Some(v) = progresso {
        return transmitir("mp3", None, move |out| v.acompanhar(p, out)).await;
    }
    if bloquear(move || banco::exigir(&s, &id)).await?.estado != "pronta" {
        return Err(ausente("Áudio indisponível.").into());
    }
    exportar(vec![p], "mp3", None).await
}
#[derive(Deserialize)]
pub struct OpenAI {
    #[serde(flatten)]
    pedido: Pedido,
    response_format: Option<String>,
}
pub async fn avulsa(State(s): State<App>, Json(p): Json<OpenAI>) -> Api<Response> {
    let formato = p.response_format.as_deref().unwrap_or("mp3");
    let vaga = s.avulsas.clone().acquire_owned().await.unwrap();
    let pedido = p.pedido;
    let app = s.clone();
    let (pedido, voz) = bloquear(move || {
        pedido.validar()?;
        let voz = vozes::preparar(&app, &pedido)?;
        Ok((pedido, voz))
    })
    .await?;
    let wav = formato == "wav";
    transmitir(formato, None, move |out| {
        let _vaga = vaga;
        if wav {
            let mut f = tempfile::tempfile()?;
            s.motor
                .sintetizar(&pedido, &voz, |v| Ok(f.write_all(&pcm(v))?))?;
            out.enviar(cabecalho(f.stream_position()?, TAXA)?)?;
            f.rewind()?;
            out.ler(&mut f)
        } else {
            s.motor.sintetizar(&pedido, &voz, |v| out.bytes(pcm(v)))
        }
    })
    .await
}
#[derive(Deserialize)]
pub struct Amostra {
    voz: String,
    #[serde(default)]
    texto: String,
}
pub async fn amostra(
    State(s): State<App>,
    Query(q): Query<Amostra>,
    req: Request,
) -> Api<Response> {
    let _vaga = s.avulsas.acquire().await.unwrap();
    let app = s.clone();
    let p = bloquear(move|| {
        const FRASE:&str = "Oi! Esta é a minha voz. Posso ler seus textos, contar histórias e dar vida às suas ideias.";
        if q.texto.chars().count()>300 {
            return Err(recusar("Use até 300 caracteres na prévia."));
        }
        let previa = !q.texto.trim().is_empty() || (q.voz.contains('+') && q.voz!=PADRAO);
        let texto = if q.texto.trim().is_empty() {FRASE} else {q.texto.trim()};
        let texto = texto.to_owned();
        let pedido = Pedido { texto,voz:q.voz,velocidade:1.,idioma:"pt-br".into() };
        pedido.validar()?;
        let voz = vozes::preparar(&app, &pedido)?;
        let mut chave = Sha256::new();
        voz.identificar(|bloco| chave.update(bloco))?;
        let hash = hexa(chave.chain_update(&pedido.texto).finalize());
        let pasta = app.dados.join("amostras");
        let prefixo = if previa {"previa-"} else {""};
        let path = pasta.join(format!("{prefixo}{hash}.mp3"));
        if path.exists() {
            return Ok(path);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&pasta)?;
        let mut e = encoder()?;
        app.motor.sintetizar(&pedido,&voz,|v| {
            tmp.write_all(&mp3(&mut e,v)?)?;
            Ok(())
        })?;
        tmp.write_all(&mp3(&mut e,&[])?)?;
        tmp.persist(&path)?;
        if previa {
            let mut arquivos:Vec<_> = fs::read_dir(pasta)?.flatten()
                .filter(|a|a.file_name().to_string_lossy().starts_with("previa-")).collect();
            arquivos.sort_by_key(|a|a.metadata().and_then(|m|m.modified()).ok());
            for a in arquivos.iter().rev().skip(20) {
                let _=fs::remove_file(a.path());
            }
        }
        Ok(path)
    }).await?;
    arquivo(p, req).await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn wav_pcm_mono_24_khz() {
        let h = cabecalho(48000, TAXA).unwrap();
        assert_eq!(h.len(), 44);
        assert_eq!(&h[..4], b"RIFF");
        assert_eq!(&h[4..8], &48036_u32.to_le_bytes());
        assert_eq!(&h[22..24], &1_u16.to_le_bytes());
        assert_eq!(&h[24..28], &24000_u32.to_le_bytes());
        assert_eq!(&h[40..44], &48000_u32.to_le_bytes());
        assert_eq!(pcm(&[-32768, 0, 32767]), [0, 128, 0, 0, 255, 127]);
        assert!(cabecalho(u32::MAX.into(), TAXA).is_err());
    }

    #[test]
    fn onda_limita_amostras_e_preserva_picos() {
        assert!(picos(&[]).is_empty());
        assert_eq!(picos(&[0, 0]), [0., 0.]);
        let mut volumes = vec![0; 100_000];
        volumes[99999] = 32768;
        let onda = picos(&volumes);
        assert_eq!(onda.len(), 160);
        assert_eq!(onda[159], 1.);
    }
}
