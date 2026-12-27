mod audio;
mod banco;
mod clonagem;
mod instalar;
mod motor;
mod projetos;
mod replica;
mod site;
mod texto;
mod vozes;

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{HeaderValue, StatusCode as Code, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use parking_lot::Mutex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use tower_http::services::ServeFile;
use uuid::Uuid;

type App = Arc<Servidor>;
type Api<T> = Result<T, Falha>;
const PADRAO: &str = "pf_dora*0.5 + af_heart*0.5";
const IDIOMAS: [(&str, &str); 7] = [
    ("pt-br", "Português"),
    ("en-us", "Inglês (EUA)"),
    ("en-gb", "Inglês (Reino Unido)"),
    ("es", "Espanhol"),
    ("fr-fr", "Francês"),
    ("it", "Italiano"),
    ("hi", "Hindi"),
];

struct Servidor {
    db: Mutex<Connection>,
    dados: PathBuf,
    modelos: PathBuf,
    nativas: Arc<instalar::Nativas>,
    vozes: vozes::Catalogo,
    motor: motor::Motor,
    filas: [mpsc::Sender<String>; 2],
    ao_vivo: Mutex<HashMap<String, Arc<audio::Progresso>>>,
    avulsas: Arc<Semaphore>,
    clonagem: Semaphore,
    clonador: vozes::Clonador,
}

#[derive(Debug)]
struct Falha(Code, String);
impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for Falha {}
impl From<anyhow::Error> for Falha {
    fn from(e: anyhow::Error) -> Self {
        e.downcast::<Falha>().unwrap_or_else(|e| {
            eprintln!("{e:#}");
            Falha(
                Code::INTERNAL_SERVER_ERROR,
                "Não foi possível concluir a operação. Consulte o terminal.".into(),
            )
        })
    }
}
impl IntoResponse for Falha {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"detail":self.1}))).into_response()
    }
}
fn recusar(m: impl Into<String>) -> anyhow::Error {
    Falha(Code::BAD_REQUEST, m.into()).into()
}
fn conflito(m: &str) -> anyhow::Error {
    Falha(Code::CONFLICT, m.into()).into()
}
fn ausente(m: &str) -> anyhow::Error {
    Falha(Code::NOT_FOUND, m.into()).into()
}
fn agora() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
fn hexa(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
fn id_valido(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn pasta(var: &str, padrao: &str) -> PathBuf {
    let home = PathBuf::from(env::var_os("HOME").expect("HOME"));
    match env::var(var).ok().filter(|s| !s.is_empty()) {
        Some(s) => s
            .strip_prefix("~/")
            .map(|p| home.join(p))
            .unwrap_or_else(|| s.into()),
        None => home.join(padrao),
    }
}
async fn bloquear<T: Send + 'static>(op: impl FnOnce() -> Result<T> + Send + 'static) -> Api<T> {
    Ok(tokio::task::spawn_blocking(op)
        .await
        .context("Falha na tarefa")??)
}

// Mesmo sem CORS, rejeitar envios de formulários e acessos por DNS rebinding.
async fn local(req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|s| s.to_str().ok())
        .unwrap_or("");
    if !host
        .parse::<axum::http::uri::Authority>()
        .is_ok_and(|a| matches!(a.host(), "localhost" | "127.0.0.1") && !host.contains('@'))
    {
        return Code::BAD_REQUEST.into_response();
    }
    if headers
        .get(header::ORIGIN)
        .is_some_and(|v| v != format!("http://{host}").as_str())
        || headers
            .get("sec-fetch-site")
            .is_some_and(|s| s == "cross-site")
    {
        return Code::FORBIDDEN.into_response();
    }
    let api = req.uri().path().starts_with("/api/");
    let v1 = req.uri().path().starts_with("/api/v1/");
    let mut r = next.run(req).await;
    let status = r.status();
    if api && (status.is_client_error() || status.is_server_error()) {
        let bytes = axum::body::to_bytes(r.into_body(), 8192)
            .await
            .unwrap_or_default();
        let obj = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
        let msg = obj["detail"]
            .as_str()
            .unwrap_or(if status == Code::PAYLOAD_TOO_LARGE {
                "Arquivo grande demais."
            } else {
                "Confira os campos e o formato do pedido."
            });
        let body = if v1 {
            json!({"error":{"message":msg,"type":if status.is_server_error(){"server_error"}else{"invalid_request_error"}}})
        } else {
            json!({"detail":msg})
        };
        r = (status, Json(body)).into_response();
    }
    let h = r.headers_mut();
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; media-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"));
    h.entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static(if api {
            "no-store"
        } else {
            "no-cache"
        }));
    r
}

async fn saude(State(s): State<App>) -> Json<Value> {
    let mut estado = s.motor.estado();
    estado["clonagem"] = s.clonador.estado();
    Json(estado)
}

fn rotas(app: App) -> Router {
    let api=Router::new()
        .route("/saude",get(saude))
        .route("/idiomas",get(||async{Json(IDIOMAS.into_iter().collect::<HashMap<_,_>>())}))
        .route("/totais",get(banco::totais))
        .route("/vozes",get(vozes::listar).delete(vozes::apagar))
        .route("/vozes/amostra",get(audio::amostra))
        .route("/vozes/gravacao",get(vozes::gravacao))
        .route("/vozes/misturar",post(vozes::misturar))
        .route("/geracoes",get(banco::historico).post(banco::gerar))
        .route("/geracoes/{id}",get(banco::buscar).delete(banco::apagar))
        .route("/geracoes/{id}/audio",get(audio::baixar))
        .route("/geracoes/{id}/ao-vivo",get(audio::ouvir))
        .route("/projetos",get(projetos::listar).post(projetos::novo))
        .route("/projetos/{id}",get(projetos::abrir).put(projetos::salvar).delete(projetos::apagar))
        .route("/projetos/{id}/gerar",post(projetos::gerar))
        .route("/projetos/{id}/audio",get(projetos::exportar))
        .route("/v1/models",get(||async{Json(json!({"object":"list","data":[{"id":"kokoro","object":"model","created":0,"owned_by":"local"}]}))}))
        .route("/v1/audio/voices",get(vozes::nomes))
        .route("/v1/audio/speech",post(audio::avulsa))
        .layer(DefaultBodyLimit::max(16<<20))
        .route("/vozes/clonar",post(vozes::clonar).layer(DefaultBodyLimit::max(61<<20)))
        .with_state(app);
    let mut site = Router::new()
        .nest("/api", api)
        .route("/static/{*caminho}", get(site::estatico));
    for caminho in [
        "/",
        "/estudio",
        "/estudio/{id}",
        "/historico",
        "/vozes",
        "/clonar",
        "/misturar",
        "/api-local",
    ] {
        site = site.route(caminho, get(site::pagina));
    }
    site.layer(middleware::from_fn(local))
}

fn main() -> Result<()> {
    // SAFETY: ainda não há outras threads.
    unsafe {
        // Só o dono lê as falas e as vozes.
        libc::umask(0o077);
        // Evita que cada thread retenha sua própria arena de memória.
        #[cfg(target_env = "gnu")]
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
    let arg = |i| env::args_os().nth(i).map(PathBuf::from);
    match env::args().nth(1).as_deref() {
        Some("--inferir") => motor::executar(arg(2).context("Modelo ausente")?),
        Some("--continuar") => replica::voxcpm::executar(&arg(2).context("Modelo ausente")?),
        Some("--replicar") => replica::chatterbox::executar(&arg(2).context("Modelo ausente")?),
        Some("--clonar") => clonagem::executar(
            &arg(2).context("Gravação ausente")?,
            &arg(3).context("Modelos ausentes")?,
            env::args()
                .nth(4)
                .and_then(|s| replica::Modelo::da_extensao(&s))
                .context("Modelo ausente")?,
        ),
        Some("--cuda") => instalar::conferir_cuda(),
        Some("--placa") => instalar::medir_placa(),
        Some(outro) => anyhow::bail!("Opção desconhecida: {outro}"),
        None => servir(),
    }
}

fn servir() -> Result<()> {
    let porta = env::var("PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse::<u16>()?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", porta))
        .context("Porta ocupada. Tente PORT=3001 cargo run --release")?;
    listener.set_nonblocking(true)?;
    let dados = pasta("SUPER_VOZ_DADOS", ".local/share/super-voz");
    let modelos = pasta("SUPER_VOZ_MODELOS", ".cache/super-fone");
    let vozes = pasta("SUPER_VOZ_VOZES", ".local/share/super-fone/vozes/kokoro");
    for p in [dados.join("falas"), dados.join("amostras"), vozes.clone()] {
        fs::create_dir_all(p)?
    }
    let lock = fs::File::create(dados.join(".zigra.lock"))?;
    lock.try_lock()
        .context("Zigra Voice já está usando esta pasta.")?;
    instalar::modelos(&modelos)?;
    instalar::espeak()?;
    let nativas = Arc::new(instalar::Nativas::preparar()?);
    let clonador = vozes::Clonador::novo(nativas.modelo_de_clonagem());
    let (texto, rx) = mpsc::channel();
    let (estudio, livro) = mpsc::channel();
    let app = Arc::new(Servidor {
        db: Mutex::new(banco::abrir(&dados)?),
        vozes: vozes::Catalogo::abrir(vozes, &modelos)?,
        motor: motor::Motor::novo(&modelos, nativas.clone(), clonador.modelo)?,
        dados,
        modelos,
        nativas,
        filas: [texto, estudio],
        ao_vivo: Mutex::default(),
        avulsas: Arc::new(Semaphore::new(3)),
        clonagem: Semaphore::new(1),
        clonador,
    });
    for fila in [rx, livro] {
        let s = app.clone();
        thread::spawn(move || {
            for id in fila {
                audio::produzir(&s, &id)
            }
        });
    }
    let s = app.clone();
    thread::spawn(move || s.clonador.instalar(&s.modelos));
    let s = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(10));
            s.motor.descansar()
        }
    });
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(async {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            println!(
                "Zigra Voice: http://localhost:{}",
                listener.local_addr()?.port()
            );
            axum::serve(listener, rotas(app)).await?;
            Ok(())
        })
}
