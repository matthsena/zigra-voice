//! Baixa, na primeira execução, os modelos e as bibliotecas nativas.
use super::*;
use anyhow::ensure;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
};

const KOKORO: &str =
    "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";
const INNO: &str = "https://huggingface.co/remsky/kokoro-inno-clone-tuner/resolve/1c8bc7bf43125cfb2dbe61ba70dd105f21f73192";
/// Origem, arquivo na pasta de modelos e SHA-256.
type Arquivo = (&'static str, &'static str, &'static str);
const MODELOS: [Arquivo; 4] = [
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
/// Redução de ruído, comum aos dois modelos de voz.
const LIMPEZA: Arquivo = (
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models",
    "dpdfnet2_48khz_hr.onnx",
    "0b399f8a58dc4d70d8cd97541f5c39869406145193b957d00a03b66070944928",
);
const CHATTERBOX_ONNX: &str = "https://huggingface.co/Masterx/chatterbox-multilingual-v3-ONNX/resolve/19b94afe41de738624b2f3afc75b4cd56221fbeb/onnx";
const PT_BR: &str = "https://huggingface.co/ResembleAI/Chatterbox-Multilingual-pt-br/resolve/b3952f18bc2eaa72b9bd7c17d2c4653bcad4770d";
/// O primeiro arquivo sai do disco depois da conversão.
const CHATTERBOX: [Arquivo; 10] = [
    (
        PT_BR,
        replica::chatterbox::conversao::ORIGINAL,
        "074aaf65255eb9cb960288f7cc72e09d3b5008f6e0b14868c0d4e5b0bd7cbb6c",
    ),
    (
        PT_BR,
        "grapheme_mtl_merged_expanded_v1.json",
        "69632f47220a788a52ce2661d096453c5655e9bf25289d89a8d832c46ee07dbf",
    ),
    (
        "https://huggingface.co/onnx-community/chatterbox-multilingual-ONNX/resolve/452d3f434aa592098f1eedac9099f33642ab2da5/onnx",
        replica::chatterbox::conversao::LINGUAGEM_GPU,
        "0c36a5bbbc2a4ed8c345033896612cd320fd0971a0f5e6447ab4cdd2d7f22e36",
    ),
    (
        CHATTERBOX_ONNX,
        replica::chatterbox::conversao::LINGUAGEM_CPU,
        "91846c24706116f87b39aac5b13aa1a67243b6f973bc433327d143b8eff9fde6",
    ),
    (
        CHATTERBOX_ONNX,
        "conditional_decoder.onnx",
        "f494d8fed14f269e969a58ccbd627cdfb5eb889d0816c7fde09621fdcb160128",
    ),
    (
        CHATTERBOX_ONNX,
        "conditional_decoder.onnx_data",
        "f41f149c1a30c273133739e873294e28dbc3c4ae6376b0a501e9cd21de286835",
    ),
    (
        CHATTERBOX_ONNX,
        "speech_encoder.onnx",
        "012a9583c0a9560afa11307b585f1e799fca0e1701bdae53fa34766da78f8eae",
    ),
    (
        CHATTERBOX_ONNX,
        "speech_encoder.onnx_data",
        "f1f663a1a03aa885f8f0fcaa730dd8dfbce8caad514093b13c9682a4a2842990",
    ),
    (
        "https://huggingface.co/ResembleAI/chatterbox/resolve/5bb1f6ee58e50c3b8d408bc82a6d3740c2db6e18",
        "ve.safetensors",
        "f0921cab452fa278bc25cd23ffd59d36f816d7dc5181dd1bef9751a7fb61f63c",
    ),
    LIMPEZA,
];
const VOXCPM_16: &str = "https://huggingface.co/moonbox-dev/VoxCPM2-ONNX/resolve/05be78c9066ebc81c7fbf411666e7966b020168c/fp16";
const VOXCPM_8: &str = "https://huggingface.co/moonbox-dev/VoxCPM2-ONNX/resolve/05be78c9066ebc81c7fbf411666e7966b020168c/int8";
const VOXCPM_4: &str = "https://huggingface.co/moonbox-dev/VoxCPM2-ONNX/resolve/05be78c9066ebc81c7fbf411666e7966b020168c/int4";
const PARAKEET: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0";
/// Os modelos de linguagem vão em 4 bits; os outros, em 16.
const VOXCPM: [Arquivo; 16] = [
    (
        VOXCPM_16,
        "heads.onnx",
        "19d9f4f6d2500ad2e86f68a46cfc7be910b44e47daddcad912dc8bd9285c988c",
    ),
    (
        VOXCPM_16,
        "fsq.onnx",
        "78076e9518465e06d0349620288b59b0935e95f5582286d60fe67669e9dd43c7",
    ),
    (
        VOXCPM_16,
        "fusion.onnx",
        "39916677f91bb0896218a610fda4695d4dd45c056c25a2a72b859d9575adaa98",
    ),
    (
        VOXCPM_16,
        "estimator.onnx",
        "057b45e894b4a40ea7fc87f66bddc6168c9f608cfa4afb27baf33a4d59980cf0",
    ),
    (
        VOXCPM_16,
        "feat_encoder.onnx",
        "38182a733bf89dcaf736874091b22d34f2b6aa97130a62f966d00ae3412c66a7",
    ),
    (
        VOXCPM_16,
        "vae_encoder.onnx",
        "f912268155d77193d6d00e0308753eb95fa63f14b5b7e4a2b06b47446b00d255",
    ),
    (
        VOXCPM_16,
        "vae_decoder.onnx",
        "e3205805aa8df85e623088a5bd0c18c4763fe871f8bf226e3c7fb55a27861db8",
    ),
    (
        VOXCPM_4,
        "residual_lm.onnx",
        "771cdf95aaf8dea8a1bdeba03143562b1c76f20b70d7463c60e86b23a2acfb8a",
    ),
    (
        VOXCPM_4,
        "base_lm.onnx",
        "40c52af0269de879585d8b1a5a038f8c95aa798e6ee14fddca40a33287211137",
    ),
    (
        VOXCPM_8,
        "text_embed.onnx",
        "06477af2a9f1a4145a76bacd9166351007498774aca795bde196dbaa97de7158",
    ),
    (
        VOXCPM_8,
        "tokenizer.json",
        "f8984687e4a92a3503d521396d454b7d68e9fdaab2a0288eb3536c7c1aa4bc20",
    ),
    (
        PARAKEET,
        "encoder.int8.onnx",
        "75746d7d8c3c386eb12e4a853f97bc821c577f2635aba078777ed3466c5dfd2f",
    ),
    (
        PARAKEET,
        "decoder.int8.onnx",
        "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
    ),
    (
        PARAKEET,
        "joiner.int8.onnx",
        "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
    ),
    (
        PARAKEET,
        "tokens.txt",
        "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
    ),
    LIMPEZA,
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

fn criar_pasta_de(arquivo: &Path) -> Result<()> {
    Ok(fs::create_dir_all(
        arquivo.parent().context("Pasta ausente")?,
    )?)
}

/// Só um processo instala por vez em cada pasta.
fn travar(dir: &Path) -> Result<fs::File> {
    fs::create_dir_all(dir)?;
    let trava = fs::File::create(dir.join(".zigra.lock"))?;
    trava.lock()?;
    Ok(trava)
}

/// Baixa e confere. Um download interrompido continua de onde parou.
fn baixar(url: &str, sha: &str, destino: &Path, avisar: &dyn Fn(u64)) -> Result<()> {
    for tentativa in 1.. {
        match tentar(url, sha, destino, avisar) {
            Err(e) if tentativa < 3 => eprintln!("{e:#}. Tentando de novo."),
            r => return r.with_context(|| format!("Falha ao baixar {url}")),
        }
    }
    unreachable!()
}
fn tentar(url: &str, sha: &str, destino: &Path, avisar: &dyn Fn(u64)) -> Result<()> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut hash = Sha256::new();
    let mut arquivo = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(destino)?;
    let mut buffer = vec![0; 1 << 18];
    let mut lidos = 0;
    loop {
        let n = arquivo.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        lidos += n as u64;
    }
    let mut resposta = agente.get(url);
    if lidos > 0 {
        resposta = resposta.header("Range", format!("bytes={lidos}-"));
    }
    let mut resposta = match resposta.call() {
        // O arquivo já estava completo ou é de outra versão.
        Err(ureq::Error::StatusCode(416)) if hexa(hash.finalize_reset()) == sha => return Ok(()),
        Err(ureq::Error::StatusCode(416)) => {
            arquivo.set_len(0)?;
            anyhow::bail!("Sobra de outro download em {}", destino.display());
        }
        r => r?,
    };
    if resposta.status() != 206 {
        arquivo.set_len(0)?;
        arquivo.rewind()?;
        hash.reset();
        lidos = 0;
    }
    let total = resposta.body().content_length().map_or(0, |n| n + lidos);
    let nome = url.rsplit('/').next().unwrap_or(url);
    let mb = |bytes: u64| bytes as f64 / 1e6;
    let terminal = io::stderr().is_terminal();
    if !terminal {
        eprintln!("Baixando {nome} ({:.0} MB)", mb(total));
    }
    let mut origem = resposta.body_mut().as_reader();
    let mut mostrado = None;
    loop {
        let n = origem.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        arquivo.write_all(&buffer[..n])?;
        lidos += n as u64;
        avisar(lidos);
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
    if hexa(hash.finalize()) != sha {
        arquivo.set_len(0)?;
        anyhow::bail!("{nome} chegou diferente do esperado");
    }
    Ok(())
}

/// Baixa os arquivos que faltam e avisa quantos bytes já estão na pasta.
fn completar(dir: &Path, lista: &[Arquivo], avisar: &dyn Fn(u64)) -> Result<()> {
    let tamanho = |nome| fs::metadata(dir.join(nome)).map_or(0, |m| m.len());
    if lista.iter().all(|m| tamanho(m.1) > 0) {
        return Ok(());
    }
    let _trava = travar(dir)?;
    let mut prontos = 0;
    for (origem, nome, sha) in lista {
        let destino = dir.join(nome);
        if tamanho(nome) == 0 {
            criar_pasta_de(&destino)?;
            let parcial = dir.join(format!("{nome}.parcial"));
            let arquivo = nome.rsplit('/').next().unwrap_or(nome);
            let avisar = |lidos| avisar(prontos + lidos);
            baixar(&format!("{origem}/{arquivo}"), sha, &parcial, &avisar)?;
            fs::rename(parcial, &destino)?;
        }
        prontos += tamanho(nome);
        avisar(prontos);
    }
    Ok(())
}
pub fn modelos(dir: &Path) -> Result<()> {
    completar(dir, &MODELOS, &|_| ())
}
/// Soma aproximada dos arquivos de um modelo de voz, em bytes.
pub fn tamanho(modelo: replica::Modelo) -> u64 {
    match modelo {
        replica::Modelo::VoxCpm => 2_907_000_000,
        replica::Modelo::Chatterbox => 3_294_000_000,
    }
}
/// Baixa o modelo das vozes clonadas. `avisar` recebe a porcentagem.
pub fn clonagem(modelo: replica::Modelo, modelos: &Path, avisar: &dyn Fn(u64)) -> Result<()> {
    use replica::chatterbox::conversao;
    let dir = modelos.join(modelo.pasta());
    let avisar = |bytes: u64| avisar((bytes * 100 / tamanho(modelo)).min(99));
    if modelo == replica::Modelo::VoxCpm {
        return completar(&dir, &VOXCPM, &avisar);
    }
    let pronto = || dir.join(conversao::TABELAS).is_file();
    // O primeiro arquivo da lista só é necessário antes da conversão.
    completar(&dir, &CHATTERBOX[usize::from(pronto())..], &avisar)?;
    if !pronto() {
        let _trava = travar(&dir)?;
        if !pronto() {
            eprintln!("Preparando o modelo de clonagem");
            conversao::converter(&dir)?;
        }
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
        baixar(url, sha, &arquivo, &|_| ())?;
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
        criar_pasta_de(&final_)?;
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
            criar_pasta_de(&final_)?;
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
    /// O modelo de voz que cabe neste computador.
    pub fn modelo_de_clonagem(&self) -> replica::Modelo {
        let modelos = [replica::Modelo::VoxCpm, replica::Modelo::Chatterbox];
        let pedido = env::var("ZIGRA_CLONAGEM").unwrap_or_default();
        if let Some(m) = modelos
            .into_iter()
            .find(|m| m.nome().eq_ignore_ascii_case(&pedido))
        {
            return m;
        }
        // O VoxCPM2 usa cerca de 4 GB da placa e é lento demais sem ela.
        let placa = || {
            let saida = self.processo("--placa").output().ok()?;
            String::from_utf8(saida.stdout)
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        modelos[usize::from(!self.gpu || placa().unwrap_or(0) < 5_500_000_000)]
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
/// Mostra a memória total da primeira placa NVIDIA, em bytes.
pub fn medir_placa() -> Result<()> {
    type Funcao<A> = unsafe extern "C" fn(A) -> i32;
    let mut bytes = 0usize;
    // SAFETY: assinaturas da API estável do driver CUDA; os ponteiros são válidos.
    unsafe {
        let cuda = libloading::Library::new("libcuda.so.1")?;
        let iniciar = cuda.get::<Funcao<u32>>(b"cuInit")?;
        let medir =
            cuda.get::<unsafe extern "C" fn(*mut usize, i32) -> i32>(b"cuDeviceTotalMem_v2")?;
        ensure!(
            iniciar(0) == 0 && medir(&mut bytes, 0) == 0,
            "Placa inacessível"
        );
    }
    println!("{bytes}");
    Ok(())
}
