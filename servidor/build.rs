//! Compila o site para WebAssembly e o prepara para ser embutido no servidor.
use std::{
    env,
    error::Error,
    fmt::Write as _,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

type Resultado<T> = Result<T, Box<dyn Error>>;
const ALVO: &str = "wasm32-unknown-unknown";

fn main() -> Resultado<()> {
    let raiz = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("..");
    let saida = PathBuf::from(env::var("OUT_DIR")?);
    for caminho in ["Cargo.toml", "Cargo.lock", "web"] {
        println!("cargo::rerun-if-changed={}", raiz.join(caminho).display());
    }

    // Uma pasta própria evita disputar a trava do Cargo que nos chamou.
    let compilados = saida.join("web");
    let mut cargo = Command::new(env::var("CARGO")?);
    cargo
        .current_dir(&raiz)
        .args(["build", "--release", "--locked", "-p", "zigra-web"])
        .args(["--target", ALVO, "--target-dir"])
        .arg(&compilados);
    // As opções do servidor e do Clippy não valem para o site.
    for var in [
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
    ] {
        cargo.env_remove(var);
    }
    if !cargo.status()?.success() {
        return Err(format!(
            "O site não compilou. Se faltar o alvo WebAssembly, rode: rustup target add {ALVO}"
        )
        .into());
    }

    let pkg = saida.join("pkg");
    let _ = fs::remove_dir_all(&pkg);
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(compilados.join(ALVO).join("release/zigra_web.wasm"))
        .web(true)?
        .typescript(false)
        .omit_default_module_path(false)
        .generate(&pkg)?;

    let gz = saida.join("gz");
    let _ = fs::remove_dir_all(&gz);
    fs::create_dir(&gz)?;
    let mut codigo = format!(
        "static INICIO: Arquivo = {};\nstatic ARQUIVOS: &[(&str, Arquivo)] = &[\n",
        embutir(&raiz.join("web/index.html"), &gz)?
    );
    for (pasta, prefixo) in [(raiz.join("web/static"), ""), (pkg, "pkg/")] {
        let mut arquivos = fs::read_dir(pasta)?
            .map(|e| Ok(e?.path()))
            .collect::<Resultado<Vec<_>>>()?;
        arquivos.sort();
        for a in arquivos.iter().filter(|a| a.is_file()) {
            let nome = format!("{prefixo}{}", nome(a));
            writeln!(codigo, "({nome:?}, {}),", embutir(a, &gz)?)?;
        }
    }
    codigo.push_str("];\n");
    fs::write(saida.join("site.rs"), codigo)?;
    Ok(())
}

fn nome(caminho: &Path) -> &str {
    caminho.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

/// Escreve o valor `Arquivo` correspondente, com uma versão compactada se for menor.
fn embutir(caminho: &Path, gz: &Path) -> Resultado<String> {
    let caminho = caminho.canonicalize()?;
    let dados = fs::read(&caminho)?;
    let tipo = match caminho.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("txt") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => return Err(format!("Tipo desconhecido: {}", caminho.display()).into()),
    };
    let mut hash = DefaultHasher::new();
    dados.hash(&mut hash);
    let mut compacto = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    compacto.write_all(&dados)?;
    let compacto = compacto.finish()?;
    let gzip = if compacto.len() < dados.len() * 9 / 10 {
        let destino = gz.join(nome(&caminho));
        fs::write(&destino, compacto)?;
        format!("Some(include_bytes!({destino:?}))")
    } else {
        "None".into()
    };
    let etag = format!("\"{:016x}\"", hash.finish());
    Ok(format!(
        "Arquivo {{ tipo: {tipo:?}, etag: {etag:?}, puro: include_bytes!({caminho:?}), gzip: {gzip} }}"
    ))
}
