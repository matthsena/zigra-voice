//! Baixa, na primeira execução, os modelos e as bibliotecas nativas.
use super::*;
use anyhow::ensure;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
};

const KOKORO: &str =
    "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";
const INNO: &str = "https://huggingface.co/remsky/kokoro-inno-clone-tuner/resolve/1c8bc7bf43125cfb2dbe61ba70dd105f21f73192";
/// Origem, arquivo na pasta de modelos e SHA-256.
const MODELOS: [(&str, &str, &str); 4] = [
    (
        KOKORO,
        "kokoro-v1.0.fp16-gpu.onnx",
        "c1610a859f3bdea01107e73e50100685af38fff88f5cd8e5c56df109ec880204",
    ),
    (
        KOKORO,
        "voices-v1.0.bin",
        "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
    ),
    (
        INNO,
        "inno-kokoro/model.onnx",
        "8ae286e103b9ef59eb47ca578f4c82c05b5c48a1ae614832c39c463eb5ccd27d",
    ),
    (
        INNO,
        "inno-kokoro/model.safetensors",
        "71cb8e93544f697043197f27fa7f13f0f9f9161076b092aaff6d0894fec2b0e8",
    ),
];
const ESPEAK: (&str, &str) = (
    "https://files.pythonhosted.org/packages/de/1e/25ec5ab07528c0fbb215a61800a38eca05c8a99445515a02d7fa5debcb32/espeakng_loader-0.2.4-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl",
    "08721baf27d13d461f6be6eed9a65277e70d68234ff484fd8b9897b222cdcb6d",
);
const ORT: &str = "1.32.0";
const ORT_CPU: &str = "bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503";
const ORT_GPU: &str = "78d4893569fb3a9ed61cb860a89241133c33e09b08d25043a1b6e72bd918099b";
/// Pacote e versão da NVIDIA, biblioteca principal e SHA-256.
const CUDA: [(&str, &str, &str, &str); 7] = [
    (
        "cuda_cudart",
        "12.9.79",
        "libcudart.so.12",
        "1f6ad42d4f530b24bfa35894ccf6b7209d2354f59101fd62ec4a6192a184ce99",
    ),
    (
        "libnvjitlink",
        "12.9.86",
        "libnvJitLink.so.12",
        "392cac3144b52ba14900bc7259ea6405ae6da88a8c704eab9bbbcc9ba4824b07",
    ),
    (
        "libcurand",
        "10.3.10.19",
        "libcurand.so.10",
        "48281b4caadb1cf790d44ac76b23c77d06f474c0b1799814f314aafec9258ad6",
    ),
    (
        "cuda_nvrtc",
        "12.9.86",
        "libnvrtc.so.12",
        "82913658363892dbc0f2638b070476234476e06e084fed60db861cb7e161a6af",
    ),
    (
        "libcublas",
        "12.9.1.4",
        "libcublas.so.12",
        "546addc4a9d82b8f23aa9ba9274b6bc0429a63008a31c759884ac24880796057",
    ),
    (
        "libcufft",
        "11.4.1.4",
        "libcufft.so.11",
        "b0e65af59b0c2f6c8ed9f5552a9b375890855b7926ae2c0404d15dcf2565bda4",
    ),
    (
        "cudnn",
        "9.29.0.40_cuda12",
        "libcudnn.so.9",
        "d941ed10c4e61ad05e6d13d6047bb5bba5d2be0d2385acc38bf238ae870f3226",
    ),
];

fn libs() -> PathBuf {
    pasta("ZIGRA_LIBS", ".cache/zigra-voice")
}

/// Só um processo instala por vez em cada pasta.
fn travar(dir: &Path) -> Result<fs::File> {
    fs::create_dir_all(dir)?;
    let trava = fs::File::create(dir.join(".zigra.lock"))?;
    trava.lock()?;
    Ok(trava)
}

fn baixar(url: &str, sha: &str, destino: &Path) -> Result<()> {
    for tentativa in 1.. {
        match tentar(url, sha, destino) {
            Err(e) if tentativa < 3 => eprintln!("{e:#}. Tentando de novo."),
            r => return r.with_context(|| format!("Falha ao baixar {url}")),
        }
    }
    unreachable!()
}
fn tentar(url: &str, sha: &str, destino: &Path) -> Result<()> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut resposta = agente.get(url).call()?;
    let total = resposta.body().content_length().unwrap_or(0);
    let nome = url.rsplit('/').next().unwrap_or(url);
    let mb = |bytes: u64| bytes as f64 / 1e6;
    let terminal = io::stderr().is_terminal();
    if !terminal {
        eprintln!("Baixando {nome} ({:.0} MB)", mb(total));
    }
    let mut origem = resposta.body_mut().as_reader();
    let mut arquivo = fs::File::create(destino)?;
    let (mut hash, mut lidos, mut mostrado) = (Sha256::new(), 0, None);
    let mut buffer = vec![0; 1 << 18];
    loop {
        let n = origem.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        arquivo.write_all(&buffer[..n])?;
        lidos += n as u64;
        let porcento = (lidos * 100).checked_div(total);
        if terminal && mostrado != Some(porcento) {
            eprint!(
                "\r\x1b[KBaixando {nome}: {}% de {:.0} MB",
                porcento.unwrap_or(0),
                mb(total)
            );
            mostrado = Some(porcento);
        }
    }
    if terminal {
        eprintln!();
    }
    let obtido: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(obtido == sha, "{nome} chegou diferente do esperado");
    Ok(())
}

pub fn modelos(dir: &Path) -> Result<()> {
    let falta = |nome| !fs::metadata(dir.join(nome)).is_ok_and(|m| m.len() > 0);
    if !MODELOS.iter().any(|m| falta(m.1)) {
        return Ok(());
    }
    let _trava = travar(dir)?;
    for (origem, nome, sha) in MODELOS.into_iter().filter(|m| falta(m.1)) {
        let destino = dir.join(nome);
        fs::create_dir_all(destino.parent().context("Pasta ausente")?)?;
        let parcial = dir.join(format!("{nome}.parcial"));
        let arquivo = nome.rsplit('/').next().unwrap_or(nome);
        baixar(&format!("{origem}/{arquivo}"), sha, &parcial)?;
        fs::rename(parcial, destino)?;
    }
    Ok(())
}

/// Baixa e extrai um pacote. A pasta só ganha o nome final depois de completa.
fn pacote(
    nome: &str,
    url: &str,
    sha: &str,
    extrair: fn(fs::File, &Path) -> Result<()>,
) -> Result<PathBuf> {
    let base = libs();
    let destino = base.join(nome);
    if destino.is_dir() {
        return Ok(destino);
    }
    ensure!(
        cfg!(all(target_os = "linux", target_arch = "x86_64")),
        "As bibliotecas nativas só estão disponíveis para Linux x86-64."
    );
    let _trava = travar(&base)?;
    if destino.is_dir() {
        return Ok(destino);
    }
    let tmp = base.join(".instalar");
    // Restos de uma instalação interrompida.
    let _ = fs::remove_dir_all(&tmp);
    let novo = tmp.join("novo");
    fs::create_dir_all(&novo)?;
    let feito = (|| {
        let arquivo = tmp.join("arquivo");
        baixar(url, sha, &arquivo)?;
        extrair(fs::File::open(arquivo)?, &novo)
            .with_context(|| format!("Falha ao extrair {nome}"))?;
        Ok(fs::rename(&novo, &destino)?)
    })();
    let _ = fs::remove_dir_all(&tmp);
    feito.map(|()| destino)
}
/// Extrai somente as bibliotecas e as licenças, sem a pasta de topo do pacote.
fn tar(origem: impl Read, destino: &Path) -> Result<()> {
    let mut achou = false;
    for item in tar::Archive::new(origem).entries()? {
        let mut item = item?;
        let caminho: PathBuf = item.path()?.components().skip(1).collect();
        let nome = caminho.to_string_lossy();
        let biblioteca = nome.starts_with("lib/") && nome.contains(".so");
        if !biblioteca && !matches!(&*nome, "LICENSE" | "ThirdPartyNotices.txt") {
            continue;
        }
        ensure!(
            caminho
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "Caminho inválido no pacote"
        );
        let final_ = destino.join(&caminho);
        fs::create_dir_all(final_.parent().context("Pasta ausente")?)?;
        item.unpack(final_)?;
        achou |= biblioteca;
    }
    ensure!(achou, "O pacote não contém bibliotecas");
    Ok(())
}
fn tgz(arquivo: fs::File, destino: &Path) -> Result<()> {
    tar(
        flate2::read::GzDecoder::new(io::BufReader::new(arquivo)),
        destino,
    )
}
fn txz(arquivo: fs::File, destino: &Path) -> Result<()> {
    let origem = io::BufReader::with_capacity(1 << 18, arquivo);
    tar(lzma_rust2::XzReader::new(origem, true), destino)
}
/// Do pacote do eSpeak NG só interessam a biblioteca e os dicionários.
fn zip_espeak(arquivo: fs::File, destino: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(io::BufReader::new(arquivo))?;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i)?;
        let Some(caminho) = item.enclosed_name() else {
            continue;
        };
        if item.is_file()
            && (caminho.starts_with("espeakng_loader/espeak-ng-data")
                || caminho.ends_with("libespeak-ng.so"))
        {
            let final_ = destino.join(caminho);
            fs::create_dir_all(final_.parent().context("Pasta ausente")?)?;
            io::copy(&mut item, &mut fs::File::create(final_)?)?;
        }
    }
    Ok(())
}

/// Biblioteca e dicionários do eSpeak NG.
pub fn espeak() -> Result<(OsString, Option<OsString>)> {
    if let Some(lib) = env::var_os("PHONEMIZER_ESPEAK_LIBRARY") {
        return Ok((lib, env::var_os("PHONEMIZER_ESPEAK_DATA_PATH")));
    }
    let dir = pacote("espeak-1.52", ESPEAK.0, ESPEAK.1, zip_espeak)?.join("espeakng_loader");
    Ok((
        dir.join("libespeak-ng.so").into(),
        Some(dir.join("espeak-ng-data").into()),
    ))
}

/// O ONNX Runtime e, com placa NVIDIA, as bibliotecas de que ele precisa.
pub struct Nativas {
    ort: PathBuf,
    cuda: Vec<PathBuf>,
    gpu: bool,
}
impl Nativas {
    pub fn preparar() -> Result<Self> {
        let gpu = env::var("ZIGRA_DISPOSITIVO").as_deref() != Ok("cpu")
            && Path::new("/dev/nvidia0").exists();
        if let Some(ort) = env::var_os("ORT_DYLIB_PATH").filter(|s| !s.is_empty()) {
            return Ok(Self {
                ort: ort.into(),
                cuda: vec![],
                gpu,
            });
        }
        if gpu {
            match Self::com_cuda() {
                Err(e) => eprintln!("Aceleração indisponível: {e:#}. Usando CPU."),
                r => return r,
            }
        }
        Ok(Self {
            ort: Self::onnx("", ORT_CPU)?,
            cuda: vec![],
            gpu: false,
        })
    }
    fn onnx(variante: &str, sha: &str) -> Result<PathBuf> {
        let nome = format!("onnxruntime-linux-x64-{variante}{ORT}");
        let url =
            format!("https://github.com/microsoft/onnxruntime/releases/download/v{ORT}/{nome}.tgz");
        Ok(pacote(&nome, &url, sha, tgz)?.join(format!("lib/libonnxruntime.so.{ORT}")))
    }
    fn com_cuda() -> Result<Self> {
        let mut nativas = Self {
            ort: Self::onnx("gpu_cuda12-", ORT_GPU)?,
            cuda: vec![],
            gpu: true,
        };
        let nome = |pacote: &str, versao: &str| format!("{pacote}-linux-x86_64-{versao}-archive");
        let baixada = CUDA.iter().any(|c| libs().join(nome(c.0, c.1)).is_dir());
        // Outro processo faz a consulta, para o servidor não reter a CUDA na memória.
        if !baixada && nativas.processo("--cuda").output()?.status.success() {
            return Ok(nativas);
        }
        for (pacote_, versao, _, sha) in CUDA {
            let familia = if pacote_ == "cudnn" { "cudnn" } else { "cuda" };
            let nome = nome(pacote_, versao);
            let url = format!(
                "https://developer.download.nvidia.com/compute/{familia}/redist/{pacote_}/linux-x86_64/{nome}.tar.xz"
            );
            nativas
                .cuda
                .push(pacote(&nome, &url, sha, txz)?.join("lib"));
        }
        Ok(nativas)
    }
    /// Este mesmo programa, em outro modo e com acesso às bibliotecas.
    pub fn processo(&self, modo: &str) -> Command {
        // Funciona mesmo se o executável for recompilado com o servidor no ar.
        let mut c = Command::new("/proc/self/exe");
        c.arg0("zigra-voice").arg(modo);
        c.env("ORT_DYLIB_PATH", &self.ort);
        c.env("ZIGRA_DISPOSITIVO", if self.gpu { "" } else { "cpu" });
        if !self.cuda.is_empty() {
            let mut caminhos = self.cuda.clone();
            if let Some(atuais) = env::var_os("LD_LIBRARY_PATH").filter(|s| !s.is_empty()) {
                caminhos.extend(env::split_paths(&atuais));
            }
            if let Ok(caminhos) = env::join_paths(caminhos) {
                c.env("LD_LIBRARY_PATH", caminhos);
            }
        }
        c
    }
}
/// Confere se o sistema já tem todas as bibliotecas da CUDA 12.
pub fn conferir_cuda() -> Result<()> {
    for (_, _, biblioteca, _) in CUDA {
        // SAFETY: bibliotecas da NVIDIA instaladas no sistema, sem uso dos símbolos.
        unsafe { libloading::Library::new(biblioteca) }?;
    }
    Ok(())
}
