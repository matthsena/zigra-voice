use super::*;
use axum::extract::Multipart;
use std::{
    io::{Read, Write},
    sync::LazyLock,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize)]
struct Perfil {
    origens: HashMap<char, String>,
    notas: HashMap<String, String>,
    centro: Vec<f32>,
    eixos: Vec<Vec<f32>>,
}
// Centro e 24 componentes principais da coleção v1.0 original.
static PERFIL: LazyLock<Perfil> =
    LazyLock::new(|| serde_json::from_str(include_str!("vozes.json")).unwrap());
const TAM: usize = 510 * 256;
pub fn decimais(bytes: &[u8]) -> Vec<f32> {
    let quartetos = bytes.as_chunks::<4>().0;
    quartetos.iter().map(|b| f32::from_le_bytes(*b)).collect()
}
/// Nomes que compõem uma expressão como `pf_dora*0.7 + af_heart*0.3`.
fn componentes(expressao: &str) -> impl Iterator<Item = &str> {
    expressao
        .split('+')
        .map(|p| p.split('*').next().unwrap().trim())
}
fn matriz(arquivo: impl Read) -> Result<Vec<f32>> {
    let mut dados = Vec::with_capacity(TAM * 4 + 128);
    arquivo
        .take((TAM * 4 + 4096) as u64)
        .read_to_end(&mut dados)?;
    anyhow::ensure!(dados.starts_with(b"\x93NUMPY\x01\0") && dados.len() >= 10);
    let pos = 10 + u16::from_le_bytes([dados[8], dados[9]]) as usize;
    anyhow::ensure!(dados.len() == pos + TAM * 4);
    let cab = std::str::from_utf8(&dados[10..pos])?;
    anyhow::ensure!(
        cab.contains("'<f4'") && cab.contains("(510, 1, 256)") && cab.contains("False")
    );
    let v = decimais(&dados[pos..]);
    anyhow::ensure!(v.iter().all(|x| x.is_finite()));
    Ok(v)
}
pub fn gravar(voz: &[f32], mut arq: fs::File) -> Result<()> {
    let mut cab =
        b"\x93NUMPY\x01\x00v\x00{'descr': '<f4', 'fortran_order': False, 'shape': (510, 1, 256), }"
            .to_vec();
    cab.resize(127, b' ');
    cab.push(b'\n');
    arq.write_all(&cab)?;
    arq.write_all(&voz.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())?;
    Ok(())
}
fn assinatura(v: &[f32]) -> Vec<f32> {
    let mut media = [0f64; 256];
    for linha in v.as_chunks::<256>().0 {
        for (m, x) in media.iter_mut().zip(linha) {
            *m += *x as f64
        }
    }
    let central: Vec<_> = media
        .iter()
        .zip(&PERFIL.centro)
        .map(|(m, c)| (*m / 510.) as f32 - c)
        .collect();
    PERFIL
        .eixos
        .iter()
        .map(|e| {
            let x = e.iter().zip(&central).map(|(a, b)| a * b).sum::<f32>();
            (x * 1000.).round() / 1000.
        })
        .collect()
}
pub struct Catalogo {
    pasta: PathBuf,
    arquivo: Mutex<zip::ZipArchive<fs::File>>,
    prontas: Vec<String>,
    fichas: Vec<Value>,
    escrita: Mutex<()>,
}
impl Catalogo {
    pub fn abrir(pasta: PathBuf, modelos: &std::path::Path) -> Result<Self> {
        let arquivo = zip::ZipArchive::new(fs::File::open(modelos.join("voices-v1.0.bin"))?)?;
        let mut prontas: Vec<_> = arquivo
            .file_names()
            .filter_map(|n| n.ok()?.strip_suffix(".npy").map(str::to_owned))
            .collect();
        prontas.sort_by_cached_key(|n| {
            let nota = PERFIL.notas.get(n).map(String::as_str).unwrap_or("C");
            (
                !n.starts_with('p'),
                nota.as_bytes()[0],
                if nota.ends_with('+') {
                    0
                } else if nota.ends_with('-') {
                    2
                } else {
                    1
                },
                n.clone(),
            )
        });
        let mut c = Self {
            arquivo: Mutex::new(arquivo),
            pasta,
            prontas,
            fichas: vec![],
            escrita: Mutex::new(()),
        };
        // Cada matriz ocupa 510 KiB. Guardamos apenas as fichas no servidor.
        c.fichas = std::iter::once(PADRAO)
            .chain(c.prontas.iter().map(String::as_str))
            .map(|n| c.ficha(n))
            .collect::<Result<_>>()?;
        Ok(c)
    }
    fn arquivo_de(&self, n: &str, ext: &str) -> PathBuf {
        self.pasta.join(format!("{n}.{ext}"))
    }
    fn pronta(&self, n: &str) -> bool {
        self.prontas.iter().any(|s| s == n)
    }
    fn minha(&self, n: &str) -> bool {
        !n.is_empty()
            && !n.contains(['/', '\\', '\0', '*', '+'])
            && !self.pronta(n)
            && self.arquivo_de(n, "npy").is_file()
    }
    fn minhas(&self) -> Result<Vec<String>> {
        let mut nomes: Vec<_> = fs::read_dir(&self.pasta)?
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .into_string()
                    .ok()?
                    .strip_suffix(".npy")
                    .map(str::to_owned)
            })
            .filter(|n| self.minha(n))
            .collect();
        nomes.sort_by_key(|s| s.to_lowercase());
        Ok(nomes)
    }
    pub fn criada(&self, n: &str) -> f64 {
        componentes(n)
            .filter(|s| self.minha(s))
            .filter_map(|s| {
                fs::metadata(self.arquivo_de(s, "npy"))
                    .ok()?
                    .modified()
                    .ok()?
                    .duration_since(UNIX_EPOCH)
                    .ok()
            })
            .map(|t| t.as_secs_f64())
            .fold(0., f64::max)
    }
    pub fn nome(&self, n: &str) -> String {
        componentes(n)
            .map(|s| {
                if self.pronta(s) {
                    let mut t = s.split_once('_').unwrap().1.to_string();
                    t[..1].make_ascii_uppercase();
                    t
                } else {
                    s.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }
    pub fn obter(&self, n: &str) -> Result<Vec<f32>> {
        if n.chars().count() > 400 {
            return Err(recusar("Nome de voz muito longo."));
        }
        let mut soma = Vec::new();
        let mut total = 0.;
        for parte in n.split('+') {
            let (nome, peso) = parte.split_once('*').unwrap_or((parte, "1"));
            let nome = nome.trim();
            let peso = peso.trim().parse::<f32>().unwrap_or(0.);
            if !(peso > 0. && peso <= 100.) {
                return Err(recusar("O peso de cada voz precisa ser maior que zero."));
            }
            let v = if self.pronta(nome) {
                matriz(self.arquivo.lock().by_name(&format!("{nome}.npy"))?)?
            } else if self.minha(nome) {
                matriz(fs::File::open(self.arquivo_de(nome, "npy"))?)
                    .map_err(|_| recusar(format!("O arquivo da voz \"{nome}\" está estragado.")))?
            } else {
                return Err(recusar(format!("Não existe a voz \"{nome}\".")));
            };
            if parte == n {
                return Ok(v);
            }
            if soma.is_empty() {
                soma.resize(TAM, 0.);
            }
            for (a, x) in soma.iter_mut().zip(v) {
                *a += x * peso;
            }
            total += peso;
        }
        for x in &mut soma {
            *x /= total
        }
        Ok(soma)
    }
    fn ficha(&self, n: &str) -> Result<Value> {
        let mut f = json!({"id":n,"nome":self.nome(n),"tipo":"pronta","origem":null,"genero":null,"nota":PERFIL.notas.get(n),"criada":self.criada(n),"partes":null,"tem_gravacao":false,"assinatura":assinatura(&self.obter(n)?)});
        if n == PADRAO {
            f["partes"] = json!([{"voz":"pf_dora","peso":0.5},{"voz":"af_heart","peso":0.5}]);
        } else if self.minha(n) {
            let receita = self.arquivo_de(n, "json");
            f["tipo"] = json!(if receita.exists() {
                "mistura"
            } else {
                "clonada"
            });
            f["tem_gravacao"] = json!(self.arquivo_de(n, "wav").is_file());
            if receita.exists() {
                f["partes"] =
                    serde_json::from_slice::<Value>(&fs::read(receita)?)?["partes"].take();
            }
        } else {
            f["origem"] = json!(PERFIL.origens.get(&n.chars().next().unwrap()));
            f["genero"] = json!(if n.as_bytes()[1] == b'f' {
                "feminina"
            } else {
                "masculina"
            });
        }
        Ok(f)
    }
    fn listar(&self) -> Result<Vec<Value>> {
        let mut lista = vec![self.fichas[0].clone()];
        for n in self.minhas()? {
            if let Ok(f) = self.ficha(&n) {
                lista.push(f)
            }
        }
        lista.extend_from_slice(&self.fichas[1..]);
        Ok(lista)
    }
    fn livre(&self, n: &str) -> Result<()> {
        if self
            .minhas()?
            .iter()
            .any(|v| v.to_lowercase() == n.to_lowercase())
        {
            return Err(recusar(format!("Já existe uma voz chamada \"{n}\".")));
        }
        Ok(())
    }
    fn guardar(&self, nome: &str, tmp: &std::path::Path, extras: &[&str]) -> Result<Value> {
        let _trava = self.escrita.lock();
        self.livre(nome)?;
        // A matriz vai por último: é ela que faz a voz aparecer na biblioteca.
        for e in extras.iter().chain(&["npy"]) {
            fs::rename(tmp.join(format!("voz.{e}")), self.arquivo_de(nome, e))?;
        }
        self.ficha(nome)
    }
}
fn novo_nome(s: &str) -> Result<String> {
    let limpo: String = s
        .nfc()
        .filter(|c| {
            c.is_alphanumeric()
                || c.is_whitespace()
                || *c == '-'
                || unicode_normalization::char::is_combining_mark(*c)
        })
        .collect();
    let nome: String = texto::espacos(&limpo).chars().take(40).collect();
    if !nome.chars().any(char::is_alphanumeric) || s.chars().count() > 100 {
        return Err(recusar("Dê um nome para a voz, com letras ou números."));
    }
    Ok(nome.trim().to_owned())
}
pub async fn listar(State(s): State<App>) -> Api<Json<Vec<Value>>> {
    bloquear(move || Ok(Json(s.vozes.listar()?))).await
}
pub async fn nomes(State(s): State<App>) -> Api<Json<Value>> {
    let Json(v) = listar(State(s)).await?;
    Ok(Json(
        json!({"voices":v.iter().map(|v|json!({"id":v["id"],"name":v["nome"]})).collect::<Vec<_>>()}),
    ))
}
#[derive(Deserialize, Serialize)]
struct Parte {
    voz: String,
    peso: f32,
}
#[derive(Deserialize)]
pub struct Mistura {
    nome: String,
    partes: Vec<Parte>,
}
pub async fn misturar(State(s): State<App>, Json(m): Json<Mistura>) -> Api<(Code, Json<Value>)> {
    bloquear(move || {
        let nome = novo_nome(&m.nome)?;
        if !(2..=4).contains(&m.partes.len())
            || m.partes
                .iter()
                .any(|p| p.voz.contains(['*', '+']) || !(p.peso > 0. && p.peso <= 1.))
        {
            return Err(recusar(
                "Escolha de duas a quatro vozes com pesos positivos até 1.",
            ));
        }
        let expr = m
            .partes
            .iter()
            .map(|p| format!("{}*{}", p.voz, p.peso))
            .collect::<Vec<_>>()
            .join(" + ");
        let tmp = tempfile::tempdir_in(&s.vozes.pasta)?;
        gravar(
            &s.vozes.obter(&expr)?,
            fs::File::create(tmp.path().join("voz.npy"))?,
        )?;
        fs::write(
            tmp.path().join("voz.json"),
            json!({"partes":m.partes}).to_string(),
        )?;
        Ok((
            Code::CREATED,
            Json(s.vozes.guardar(&nome, tmp.path(), &["json"])?),
        ))
    })
    .await
}
/// Cria os arquivos da voz ao lado da gravação, em outro processo.
fn analisar(s: &App, audio: &std::path::Path) -> Result<()> {
    s.clonador.conferir()?;
    let saida = s
        .nativas
        .processo("--clonar")
        .arg(audio)
        .arg(&s.modelos)
        .arg(s.clonador.modelo.extensao())
        .output()?;
    if !saida.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&saida.stderr));
        return Err(recusar(if saida.stdout.is_empty() {
            "Erro ao criar a voz. Confira o áudio e o modelo.".into()
        } else {
            String::from_utf8_lossy(&saida.stdout).into_owned()
        }));
    }
    Ok(())
}
/// Escolhe como falar: em português, uma voz clonada usa a própria gravação.
/// Misturas e outros idiomas usam a matriz da Kokoro.
pub fn preparar(s: &App, p: &banco::Pedido) -> Result<motor::Voz> {
    let nome = p.voz.trim();
    let gravacao = s.vozes.arquivo_de(nome, "wav");
    let vox = s.clonador.modelo == replica::Modelo::VoxCpm;
    if !(vox || p.idioma == "pt-br") || !s.vozes.minha(nome) || !gravacao.is_file() {
        return Ok(motor::Voz::Kokoro(s.vozes.obter(&p.voz)?));
    }
    s.clonador.conferir()?;
    let extensao = s.clonador.modelo.extensao();
    let identidade = s.vozes.arquivo_de(nome, extensao);
    if !identidade.is_file() {
        // Vozes criadas com outro modelo: aproveita a gravação guardada.
        let _trava = s.vozes.escrita.lock();
        if !identidade.is_file() {
            let tmp = tempfile::tempdir_in(&s.vozes.pasta)?;
            let audio = tmp.path().join("entrada");
            fs::copy(&gravacao, &audio)?;
            analisar(s, &audio)?;
            fs::rename(tmp.path().join("voz").with_extension(extensao), &identidade)?;
        }
    }
    Ok(motor::Voz::Clonada(identidade))
}
/// O modelo de clonagem deste computador, baixado em segundo plano.
pub struct Clonador {
    pub modelo: replica::Modelo,
    estado: Mutex<Preparo>,
}
#[derive(Clone, Default)]
enum Preparo {
    #[default]
    Inicio,
    Baixando(u64),
    Pronto,
    Falhou(String),
}
impl Clonador {
    pub fn novo(modelo: replica::Modelo) -> Self {
        Self {
            modelo,
            estado: Mutex::default(),
        }
    }
    pub fn instalar(&self, modelos: &std::path::Path) {
        let avisar = |porcento| *self.estado.lock() = Preparo::Baixando(porcento);
        let fim = match instalar::clonagem(self.modelo, modelos, &avisar) {
            Ok(()) => Preparo::Pronto,
            Err(e) => {
                eprintln!("Modelo de clonagem: {e:#}");
                Preparo::Falhou(e.to_string())
            }
        };
        *self.estado.lock() = fim;
    }
    pub fn estado(&self) -> Value {
        let (pronta, progresso, erro) = match &*self.estado.lock() {
            Preparo::Inicio => (false, 0, String::new()),
            Preparo::Baixando(n) => (false, *n, String::new()),
            Preparo::Pronto => (true, 100, String::new()),
            Preparo::Falhou(e) => (false, 0, e.clone()),
        };
        let gigas = instalar::tamanho(self.modelo) as f64 / 1e9;
        let modelo = self.modelo.nome();
        json!({"modelo":modelo,"pronta":pronta,"progresso":progresso,"gigas":gigas,"erro":erro})
    }
    fn conferir(&self) -> Result<()> {
        match &*self.estado.lock() {
            Preparo::Pronto => Ok(()),
            Preparo::Falhou(_) => Err(conflito(
                "Não consegui baixar o modelo de clonagem. Confira a internet e o espaço em disco e reinicie o Zigra Voice.",
            )),
            Preparo::Baixando(n) => Err(conflito(&format!(
                "O modelo de clonagem ainda está sendo baixado ({n}%). Tente de novo daqui a pouco."
            ))),
            Preparo::Inicio => Err(conflito(
                "O modelo de clonagem está sendo preparado. Tente de novo daqui a pouco.",
            )),
        }
    }
}
pub async fn clonar(State(s): State<App>, mut form: Multipart) -> Api<(Code, Json<Value>)> {
    use tokio::io::AsyncWriteExt;
    let _vaga = s.clonagem.acquire().await.unwrap();
    let tmp = tempfile::tempdir_in(&s.vozes.pasta).context("Pasta de envio")?;
    let audio = tmp.path().join("entrada");
    let mut nome = String::new();
    let mut autorizado = false;
    let falhou = |_| Falha(Code::BAD_REQUEST, "Envio de áudio inválido.".into());
    while let Some(mut campo) = form.next_field().await.map_err(falhou)? {
        match campo.name().unwrap_or("") {
            "audio" => {
                let mut f = tokio::fs::File::create(&audio)
                    .await
                    .context("Arquivo de áudio")?;
                let mut total = 0;
                while let Some(chunk) = campo.chunk().await.map_err(falhou)? {
                    total += chunk.len();
                    if total > 60 << 20 {
                        return Err(Falha(
                            Code::PAYLOAD_TOO_LARGE,
                            "O arquivo passa de 60 MB.".into(),
                        ));
                    }
                    f.write_all(&chunk).await.context("Envio")?;
                }
                f.flush().await.context("Envio")?;
            }
            "nome" | "autorizado" => {
                let chave = campo.name().unwrap().to_string();
                let mut dados = vec![];
                while let Some(chunk) = campo.chunk().await.map_err(falhou)? {
                    if dados.len() + chunk.len() > 512 {
                        return Err(recusar("Campo muito longo.").into());
                    }
                    dados.extend_from_slice(&chunk);
                }
                if chave == "nome" {
                    nome = String::from_utf8_lossy(&dados).into_owned()
                } else {
                    autorizado = dados == b"true"
                }
            }
            _ => (),
        }
    }
    if !autorizado {
        return Err(
            recusar("Confirme que a voz é sua ou que você tem autorização para cloná-la.").into(),
        );
    }
    let app = s.clone();
    bloquear(move || {
        let nome = novo_nome(&nome)?;
        app.vozes.livre(&nome)?;
        analisar(&app, &audio)?;
        Ok((
            Code::CREATED,
            Json(
                app.vozes
                    .guardar(&nome, tmp.path(), &["wav", app.clonador.modelo.extensao()])?,
            ),
        ))
    })
    .await
}
#[derive(Deserialize)]
pub struct Voz {
    voz: String,
}
pub async fn gravacao(State(s): State<App>, Query(q): Query<Voz>, req: Request) -> Api<Response> {
    if !s.vozes.minha(&q.voz) {
        return Err(recusar("Essa voz não tem gravação original.").into());
    }
    audio::arquivo(s.vozes.arquivo_de(&q.voz, "wav"), req).await
}
pub async fn apagar(State(s): State<App>, Query(q): Query<Voz>) -> Api<Code> {
    bloquear(move || {
        let _trava = s.vozes.escrita.lock();
        if !s.vozes.minha(&q.voz) {
            return Err(recusar("Só dá para apagar as vozes que você criou."));
        }
        for e in ["npy", "json", "wav", "fala", "vox", "vox2"] {
            let p = s.vozes.arquivo_de(&q.voz, e);
            if p.exists() {
                fs::remove_file(p)?
            }
        }
        Ok(Code::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_normalizados_e_limitados() {
        for (texto, esperado) in [
            ("Joa\u{0303}o", "João"),
            ("Zé\t II", "Zé II"),
            ("a_b*c+d/..", "abcd"),
            ("हिंदी", "हिंदी"),
        ] {
            assert_eq!(novo_nome(texto).unwrap(), esperado);
        }
        assert_eq!(novo_nome(&"a".repeat(60)).unwrap().len(), 40);
        for nome in ["  ", " - ", "_", "***", "../"] {
            assert!(novo_nome(nome).is_err());
        }
    }

    #[test]
    fn matriz_de_voz_preserva_pesos_e_recusa_dados_invalidos() {
        let arquivo = tempfile::NamedTempFile::new().unwrap();
        let mut dados: Vec<_> = (0..TAM).map(|i| i as f32 / TAM as f32).collect();
        gravar(&dados, arquivo.reopen().unwrap()).unwrap();
        assert_eq!(matriz(arquivo.reopen().unwrap()).unwrap(), dados);
        dados[10] = f32::NAN;
        gravar(&dados, arquivo.reopen().unwrap()).unwrap();
        assert!(matriz(arquivo.reopen().unwrap()).is_err());
        assert!(matriz(&b"truncado"[..]).is_err());
    }
}
