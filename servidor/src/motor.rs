use super::*;
use ort::{ep, session::Session, value::Tensor};
use std::{
    io::{BufRead, Read, Write},
    process::{Child, Command, Stdio},
    time::Instant,
};

// As bibliotecas da CUDA retêm páginas e um contexto mesmo após o drop de
// Session. Um processo Rust por sessão libera também esses recursos ao sair.
struct Inferencia(Child);
impl Inferencia {
    fn abrir(caminho: &std::path::Path) -> Result<(Self, bool)> {
        let mut processo = Self(
            Command::new(env::current_exe()?)
                .arg("--inferir")
                .arg(caminho)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let mut gpu = [0];
        processo
            .0
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut gpu)
            .context("O ONNX Runtime não iniciou")?;
        Ok((processo, gpu[0] == 1))
    }
    fn executar(&mut self, tokens: &[i64], estilo: &[f32], ritmo: f32) -> Result<Vec<i16>> {
        let mut linha = serde_json::to_vec(&(tokens, estilo, ritmo))?;
        linha.push(b'\n');
        self.0.stdin.as_mut().unwrap().write_all(&linha)?;
        let saida = self.0.stdout.as_mut().unwrap();
        let mut tamanho = [0; 4];
        saida
            .read_exact(&mut tamanho)
            .context("A síntese foi interrompida")?;
        let mut bytes = vec![0; u32::from_le_bytes(tamanho) as usize];
        saida.read_exact(&mut bytes)?;
        Ok(bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| i16::from_le_bytes(*x))
            .collect())
    }
}
impl Drop for Inferencia {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}
/// Abre um modelo na placa, se pedido e possível, ou no processador.
pub fn sessao(caminho: &std::path::Path, mut gpu: bool) -> Result<(Session, bool)> {
    let env = ort::init_from(
        env::var("ORT_DYLIB_PATH").context("Use ./iniciar.sh para configurar o ONNX Runtime.")?,
    )?
    .build()?;
    let abrir = |gpu: bool| -> ort::Result<Session> {
        let mut b = Session::builder(&env)?
            .with_log_level(ort::logging::LogLevel::Error)?
            .with_intra_threads(if gpu { 1 } else { 4 })?
            .with_intra_op_spinning(false)?
            .with_memory_pattern(false)?;
        if gpu {
            b = b.with_execution_providers([ep::CUDA::default()
                .with_arena_extend_strategy(ep::ArenaExtendStrategy::SameAsRequested)
                .with_conv_algorithm_search(ep::cuda::ConvAlgorithmSearch::Default)
                .with_conv_max_workspace(false)
                .build()
                .error_on_failure()])?;
        }
        b.commit_from_file(caminho)
    };
    let rede = match abrir(gpu) {
        Err(e) if gpu => {
            eprintln!("CUDA indisponível: {e}. Usando CPU.");
            gpu = false;
            abrir(false)?
        }
        r => r?,
    };
    Ok((rede, gpu))
}
pub fn executar(caminho: PathBuf) -> Result<()> {
    let gpu = env::var("ZIGRA_DISPOSITIVO").as_deref() != Ok("cpu")
        && std::path::Path::new("/dev/nvidia0").exists();
    let (mut rede, gpu) = sessao(&caminho, gpu)?;
    let mut saida = std::io::BufWriter::new(std::io::stdout().lock());
    saida.write_all(&[gpu as u8])?;
    saida.flush()?;
    for linha in std::io::stdin().lock().lines() {
        let (tokens, estilo, ritmo): (Vec<i64>, Vec<f32>, f32) = serde_json::from_str(&linha?)?;
        let som = Motor::rodar(&mut rede, &tokens, &estilo, ritmo)?;
        saida.write_all(&(som.len() as u32 * 2).to_le_bytes())?;
        saida.write_all(&audio::pcm(&som))?;
        saida.flush()?;
    }
    Ok(())
}

struct Sessao {
    rede: Option<Inferencia>,
    ultimo: Instant,
}
pub struct Motor {
    caminho: PathBuf,
    vocab: HashMap<char, i64>,
    interno: Mutex<Sessao>,
    estado: Mutex<Value>,
    espera: Duration,
}
impl Motor {
    pub fn novo(modelos: &std::path::Path) -> Result<Self> {
        #[derive(Deserialize)]
        struct Config {
            vocab: HashMap<char, i64>,
        }
        let caminho = modelos.join("kokoro-v1.0.fp16-gpu.onnx");
        anyhow::ensure!(
            caminho.is_file(),
            "Rode ./baixar_modelos.sh para obter a Kokoro."
        );
        Ok(Self {
            caminho,
            vocab: serde_json::from_str::<Config>(include_str!("kokoro.json"))?.vocab,
            interno: Mutex::new(Sessao {
                rede: None,
                ultimo: Instant::now(),
            }),
            estado: Mutex::new(json!({"pronta":true,"carregada":false,"na_placa":false,"erro":""})),
            espera: Duration::from_secs(
                env::var("ZIGRA_OCIOSO")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(180),
            ),
        })
    }
    pub fn estado(&self) -> Value {
        self.estado.lock().clone()
    }
    pub fn descansar(&self) {
        if let Some(mut s) = self.interno.try_lock()
            && s.ultimo.elapsed() >= self.espera
            && s.rede.take().is_some()
        {
            *self.estado.lock() =
                json!({"pronta":true,"carregada":false,"na_placa":false,"erro":""});
        }
    }
    pub fn sintetizar(
        &self,
        p: &banco::Pedido,
        voz: &[f32],
        mut escrever: impl FnMut(&[i16]) -> Result<()>,
    ) -> Result<()> {
        for (trecho, pausa) in texto::separar_trechos(&p.texto) {
            let ipa = texto::preparar(&trecho, &p.idioma)?;
            if ipa.chars().any(char::is_alphabetic) {
                let ids = ipa
                    .chars()
                    .filter_map(|c| self.vocab.get(&c).copied())
                    .collect::<Vec<_>>();
                let mut resto = &ids[..];
                while !resto.is_empty() {
                    // Limite de 512, incluindo os dois tokens de borda.
                    let n = if resto.len() > 510 {
                        resto[..510]
                            .iter()
                            .rposition(|v| *v == 16)
                            .filter(|&i| i > 240)
                            .unwrap_or(509)
                            + 1
                    } else {
                        resto.len()
                    };
                    let (trecho, proximo) = resto.split_at(n);
                    let som =
                        self.inferir(trecho, &voz[(n - 1) * 256..n * 256], p.velocidade as f32)?;
                    escrever(&som)?;
                    resto = proximo;
                }
            }
            if pausa > 0. {
                escrever(&vec![0; (pausa * audio::TAXA as f64) as usize])?
            }
        }
        Ok(())
    }
    fn inferir(&self, tokens: &[i64], estilo: &[f32], ritmo: f32) -> Result<Vec<i16>> {
        let mut s = self.interno.lock();
        if s.rede.is_none() {
            *self.estado.lock() = json!({"pronta":false,"carregada":false,"erro":""});
            let (rede, gpu) = Inferencia::abrir(&self.caminho).inspect_err(|e| {
                self.estado.lock()["erro"] = json!(format!("Falha ao abrir Kokoro: {e}"));
            })?;
            s.rede = Some(rede);
            *self.estado.lock() = json!({"pronta":true,"carregada":true,"na_placa":gpu,"erro":""});
        }
        let r = s.rede.as_mut().unwrap().executar(tokens, estilo, ritmo);
        s.ultimo = Instant::now();
        if let Err(e) = &r {
            s.rede = None;
            *self.estado.lock() = json!({"pronta":false,"carregada":false,"erro":e.to_string()});
        }
        r
    }
    fn rodar(rede: &mut Session, tokens: &[i64], estilo: &[f32], ritmo: f32) -> Result<Vec<i16>> {
        let mut entrada = vec![0];
        entrada.extend_from_slice(tokens);
        entrada.push(0);
        let saida = rede.run(ort::inputs![
            "tokens"=>Tensor::from_array(([1,entrada.len()],entrada))?,
            "style"=>Tensor::from_array(([1,256],estilo.to_vec()))?,
            "speed"=>Tensor::from_array(([1],vec![ritmo]))?
        ])?;
        let (_, som) = saida[0].try_extract_tensor::<f32>()?;
        let inicio = som
            .iter()
            .position(|x| x.abs() > 0.002)
            .unwrap_or(0)
            .saturating_sub(720);
        let fim = (som
            .iter()
            .rposition(|x| x.abs() > 0.002)
            .unwrap_or(som.len())
            + 1200)
            .min(som.len());
        Ok(som[inicio..fim]
            .iter()
            .map(|x| (x.clamp(-1., 1.) * 32767.) as i16)
            .collect())
    }
}
