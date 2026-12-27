use super::*;
use ort::{environment::Environment, ep, session::Session, value::Tensor};
use std::{
    io::{BufRead, Read, Write},
    process::{Child, Stdio},
    sync::OnceLock,
    time::Instant,
};

// As bibliotecas da CUDA retêm páginas e um contexto mesmo após o drop de
// Session. Um processo Rust por sessão libera também esses recursos ao sair.
struct Inferencia(Child);
impl Inferencia {
    fn abrir(nativas: &instalar::Nativas, modelo: &Modelo) -> Result<(Self, bool)> {
        let mut processo = Self(
            nativas
                .processo(modelo.modo)
                .arg(&modelo.caminho)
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
    fn executar(&mut self, pedido: &impl Serialize) -> Result<Vec<i16>> {
        let mut linha = serde_json::to_vec(pedido)?;
        linha.push(b'\n');
        self.0.stdin.as_mut().unwrap().write_all(&linha)?;
        let saida = self.0.stdout.as_mut().unwrap();
        let mut tamanho = [0; 4];
        saida
            .read_exact(&mut tamanho)
            .context("A síntese foi interrompida")?;
        let mut bytes = vec![0; u32::from_le_bytes(tamanho) as usize];
        saida.read_exact(&mut bytes)?;
        Ok(audio::amostras(&bytes))
    }
}
impl Drop for Inferencia {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}
pub fn quer_gpu() -> bool {
    env::var("ZIGRA_DISPOSITIVO").as_deref() != Ok("cpu")
}
/// Abre um modelo na placa ou no processador.
pub fn sessao(caminho: &std::path::Path, gpu: bool) -> Result<Session> {
    // O ONNX Runtime aceita um só ambiente por processo.
    static AMBIENTE: OnceLock<Environment> = OnceLock::new();
    let ambiente = match AMBIENTE.get() {
        Some(a) => a,
        None => {
            let biblioteca = env::var("ORT_DYLIB_PATH").context("ONNX Runtime ausente")?;
            let novo = ort::init_from(biblioteca)?.build()?;
            AMBIENTE.get_or_init(|| novo)
        }
    };
    // Os erros do construtor não passam entre threads; os de `ort::Result`, sim.
    let abrir = || -> ort::Result<Session> {
        let mut b = Session::builder(ambiente)?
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
    let sessao = abrir()?;
    // Devolve ao sistema a memória que serviu só para abrir o modelo.
    // SAFETY: a função aceita qualquer valor e só mexe em blocos já livres.
    unsafe { libc::malloc_trim(0) };
    Ok(sessao)
}
/// Responde aos pedidos do servidor, um por linha, até ele fechar a entrada.
pub fn atender<P: serde::de::DeserializeOwned>(
    gpu: bool,
    mut gerar: impl FnMut(P) -> Result<Vec<i16>>,
) -> Result<()> {
    let mut saida = std::io::BufWriter::new(std::io::stdout().lock());
    saida.write_all(&[gpu as u8])?;
    saida.flush()?;
    for linha in std::io::stdin().lock().lines() {
        let som = gerar(serde_json::from_str(&linha?)?)?;
        saida.write_all(&(som.len() as u32 * 2).to_le_bytes())?;
        saida.write_all(&audio::pcm(&som))?;
        saida.flush()?;
    }
    Ok(())
}
/// Tira o silêncio das pontas, com uma pequena folga.
pub fn aparar(som: &[f32]) -> &[f32] {
    let alto = |x: &f32| x.abs() > 0.002;
    let inicio = som.iter().position(alto).unwrap_or(0).saturating_sub(720);
    let fim = som.iter().rposition(alto).unwrap_or(som.len()) + 1200;
    &som[inicio..fim.min(som.len())]
}
pub fn executar(caminho: PathBuf) -> Result<()> {
    let mut gpu = quer_gpu();
    let mut rede = match sessao(&caminho, gpu) {
        Err(e) if gpu => {
            eprintln!("CUDA indisponível: {e:#}. Usando CPU.");
            gpu = false;
            sessao(&caminho, false)?
        }
        r => r?,
    };
    atender(gpu, |(tokens, estilo, ritmo): (Vec<i64>, Vec<f32>, f32)| {
        Motor::rodar(&mut rede, &tokens, &estilo, ritmo)
    })
}

fn situacao(pronta: bool, carregada: bool, na_placa: bool, erro: &str) -> Value {
    json!({"pronta":pronta,"carregada":carregada,"na_placa":na_placa,"erro":erro})
}

struct Sessao {
    rede: Option<Inferencia>,
    ultimo: Instant,
}
/// Um modelo que abre no primeiro pedido e fecha depois de um tempo parado.
struct Modelo {
    nome: &'static str,
    modo: &'static str,
    caminho: PathBuf,
    interno: Mutex<Sessao>,
    estado: Mutex<Value>,
}
impl Modelo {
    fn novo(nome: &'static str, modo: &'static str, caminho: PathBuf) -> Self {
        Self {
            nome,
            modo,
            caminho,
            interno: Mutex::new(Sessao {
                rede: None,
                ultimo: Instant::now(),
            }),
            estado: Mutex::new(situacao(true, false, false, "")),
        }
    }
    fn descansar(&self, espera: Duration) {
        if let Some(mut s) = self.interno.try_lock()
            && s.ultimo.elapsed() >= espera
            && s.rede.take().is_some()
        {
            *self.estado.lock() = situacao(true, false, false, "");
        }
    }
    fn inferir(&self, nativas: &instalar::Nativas, pedido: &impl Serialize) -> Result<Vec<i16>> {
        let mut s = self.interno.lock();
        if s.rede.is_none() {
            *self.estado.lock() = situacao(false, false, false, "");
            let (rede, gpu) = Inferencia::abrir(nativas, self).inspect_err(|e| {
                let nome = self.nome;
                self.estado.lock()["erro"] = json!(format!("Falha ao abrir {nome}: {e}"));
            })?;
            s.rede = Some(rede);
            *self.estado.lock() = situacao(true, true, gpu, "");
        }
        let r = s.rede.as_mut().unwrap().executar(pedido);
        s.ultimo = Instant::now();
        if let Err(e) = &r {
            s.rede = None;
            *self.estado.lock() = situacao(false, false, false, &e.to_string());
        }
        r
    }
}
/// Uma matriz da Kokoro ou a identidade de uma voz clonada.
pub enum Voz {
    Kokoro(Vec<f32>),
    Clonada(PathBuf),
}
impl Voz {
    /// Entrega o conteúdo que distingue esta voz das outras, em blocos.
    pub fn identificar(&self, mut usar: impl FnMut(&[u8])) -> Result<()> {
        match self {
            Self::Kokoro(matriz) => {
                for bloco in matriz.as_chunks::<256>().0 {
                    usar(bloco.map(f32::to_le_bytes).as_flattened());
                }
            }
            Self::Clonada(arquivo) => usar(&fs::read(arquivo)?),
        }
        Ok(())
    }
}
pub struct Motor {
    kokoro: Modelo,
    clonadas: Modelo,
    nativas: Arc<instalar::Nativas>,
    vocab: HashMap<char, i64>,
    espera: Duration,
}
impl Motor {
    pub fn novo(
        modelos: &std::path::Path,
        nativas: Arc<instalar::Nativas>,
        clonagem: replica::Modelo,
    ) -> Result<Self> {
        #[derive(Deserialize)]
        struct Config {
            vocab: HashMap<char, i64>,
        }
        Ok(Self {
            kokoro: Modelo::novo(
                "Kokoro 1.0",
                "--inferir",
                modelos.join("kokoro-v1.0.fp16-gpu.onnx"),
            ),
            clonadas: Modelo::novo(
                clonagem.nome(),
                clonagem.modo(),
                modelos.join(clonagem.pasta()),
            ),
            nativas,
            vocab: serde_json::from_str::<Config>(include_str!("kokoro.json"))?.vocab,
            espera: Duration::from_secs(
                env::var("ZIGRA_OCIOSO")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(180),
            ),
        })
    }
    /// Situação do modelo em uso; sem nenhum aberto, a da Kokoro.
    pub fn estado(&self) -> Value {
        let clonadas = self.clonadas.estado.lock().clone();
        let abrindo = clonadas["pronta"] == false && clonadas["erro"] == "";
        let (mut estado, modelo) = if clonadas["carregada"] == true || abrindo {
            (clonadas.clone(), self.clonadas.nome)
        } else {
            (self.kokoro.estado.lock().clone(), self.kokoro.nome)
        };
        estado["modelo"] = json!(modelo);
        if estado["erro"] == "" {
            estado["erro"] = clonadas["erro"].clone();
        }
        estado
    }
    pub fn descansar(&self) {
        self.kokoro.descansar(self.espera);
        self.clonadas.descansar(self.espera);
    }
    pub fn sintetizar(
        &self,
        p: &banco::Pedido,
        voz: &Voz,
        mut escrever: impl FnMut(&[i16]) -> Result<()>,
    ) -> Result<()> {
        for (trecho, pausa) in texto::separar_trechos(&p.texto) {
            match voz {
                Voz::Kokoro(voz) => self.kokoro(&trecho, p, voz, &mut escrever)?,
                Voz::Clonada(voz) => {
                    for texto in texto::narrar(&trecho, &p.idioma)? {
                        let pedido = replica::Pedido {
                            voz: voz.clone(),
                            texto,
                            ritmo: p.velocidade as f32,
                        };
                        escrever(&self.clonadas.inferir(&self.nativas, &pedido)?)?;
                    }
                }
            }
            if pausa > 0. {
                escrever(&vec![0; (pausa * audio::TAXA as f64) as usize])?
            }
        }
        Ok(())
    }
    fn kokoro(
        &self,
        trecho: &str,
        p: &banco::Pedido,
        voz: &[f32],
        escrever: &mut impl FnMut(&[i16]) -> Result<()>,
    ) -> Result<()> {
        let ipa = texto::preparar(trecho, &p.idioma)?;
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
                let estilo = &voz[(n - 1) * 256..n * 256];
                let pedido = (trecho, estilo, p.velocidade as f32);
                escrever(&self.kokoro.inferir(&self.nativas, &pedido)?)?;
                resto = proximo;
            }
        }
        Ok(())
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
        Ok(audio::em_i16(aparar(som)))
    }
}
