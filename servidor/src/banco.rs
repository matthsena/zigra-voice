use super::*;
use rusqlite::{OptionalExtension, Row, functions::FunctionFlags, params};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn abrir(dados: &std::path::Path) -> Result<Connection> {
    let db = Connection::open(dados.join("super-voz.db"))?;
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS geracoes (
            id text primary key, origem text not null, texto text not null, voz text not null, voz_nome text not null,
            idioma text not null, velocidade real not null, estado text not null, erro text not null default '',
            duracao real not null default 0, demora real not null default 0, picos text not null default '[]',
            criada real not null);
        CREATE INDEX IF NOT EXISTS geracoes_por_data ON geracoes (origem, criada desc);
        CREATE TABLE IF NOT EXISTS projetos (
            id text primary key, titulo text not null, idioma text not null, blocos text not null,
            criado real not null, mudado real not null);")?;
    db.create_scalar_function(
        "simples",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_UTF8,
        |c| {
            let s: String = c.get(0)?;
            Ok(s.nfd()
                .filter(|c| !is_combining_mark(*c))
                .collect::<String>()
                .to_lowercase())
        },
    )?;
    let mut stmt=db.prepare("DELETE FROM geracoes WHERE estado IN ('erro','gerando') OR
        (origem='estudio' AND criada<? AND id NOT IN
        (SELECT json_extract(b.value,'$.geracao') FROM projetos p,json_each(p.blocos) b WHERE json_extract(b.value,'$.geracao') IS NOT NULL)) RETURNING id")?;
    for item in stmt.query_map([agora() - 86400.], |r| r.get::<_, String>(0))? {
        let id = item?;
        if id_valido(&id) {
            let _ = fs::remove_file(dados.join(format!("falas/{id}.wav")));
        }
    }
    drop(stmt);
    Ok(db)
}

pub fn padrao() -> String {
    PADRAO.into()
}
pub fn pt() -> String {
    "pt-br".into()
}
pub fn normal() -> f64 {
    1.
}
/// Limite de caracteres de uma fala ou de um bloco.
pub const LETRAS: usize = 50_000;
pub fn ritmo_valido(velocidade: f64) -> bool {
    (0.5..=2.).contains(&velocidade)
}
pub fn validar_idioma(s: &str) -> Result<()> {
    if !IDIOMAS.iter().any(|(k, _)| *k == s) {
        return Err(recusar("Idioma não disponível."));
    }
    Ok(())
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Pedido {
    #[serde(alias = "input")]
    pub texto: String,
    #[serde(default = "padrao", alias = "voice")]
    pub voz: String,
    #[serde(default = "pt", alias = "language")]
    pub idioma: String,
    #[serde(default = "normal", alias = "speed")]
    pub velocidade: f64,
}
impl Pedido {
    pub fn validar(&self) -> Result<()> {
        validar_idioma(&self.idioma)?;
        if self.texto.chars().count() > LETRAS {
            return Err(recusar("Limite de 50.000 caracteres por fala."));
        }
        if !texto::tem_fala(&self.texto) {
            return Err(recusar("Escreva um texto para a voz falar."));
        }
        if !ritmo_valido(self.velocidade) {
            return Err(recusar("A velocidade deve ficar entre 0,5 e 2."));
        }
        Ok(())
    }
}
#[derive(Serialize, Clone)]
pub struct Fala {
    pub id: String,
    pub origem: String,
    pub voz_nome: String,
    #[serde(flatten)]
    pub pedido: Pedido,
    pub estado: String,
    pub erro: String,
    pub duracao: f64,
    pub demora: f64,
    pub picos: Vec<f32>,
    pub criada: f64,
}
fn ler(r: &Row) -> rusqlite::Result<Fala> {
    Ok(Fala {
        id: r.get("id")?,
        origem: r.get("origem")?,
        voz_nome: r.get("voz_nome")?,
        pedido: Pedido {
            texto: r.get("texto")?,
            voz: r.get("voz")?,
            idioma: r.get("idioma")?,
            velocidade: r.get("velocidade")?,
        },
        estado: r.get("estado")?,
        erro: r.get("erro")?,
        duracao: r.get("duracao")?,
        demora: r.get("demora")?,
        picos: serde_json::from_str(&r.get::<_, String>("picos")?).unwrap_or_default(),
        criada: r.get("criada")?,
    })
}
pub fn achar(db: &Connection, id: &str) -> Result<Option<Fala>> {
    if !id_valido(id) {
        return Ok(None);
    }
    Ok(db
        .prepare_cached("SELECT * FROM geracoes WHERE id=?")?
        .query_row([id], ler)
        .optional()?)
}
pub fn exigir(s: &App, id: &str) -> Result<Fala> {
    achar(&s.db.lock(), id)?.ok_or_else(|| ausente("Essa fala não existe mais."))
}
pub fn inserir(s: &App, db: &Connection, p: Pedido, origem: &str) -> Result<Fala> {
    let f = Fala {
        id: id(),
        origem: origem.into(),
        voz_nome: s.vozes.nome(&p.voz),
        pedido: p,
        estado: "gerando".into(),
        erro: String::new(),
        duracao: 0.,
        demora: 0.,
        picos: vec![],
        criada: agora(),
    };
    db.prepare_cached("INSERT INTO geracoes (id,origem,texto,voz,voz_nome,idioma,velocidade,estado,criada) VALUES (?,?,?,?,?,?,?,?,?)")?
        .execute(params![f.id,origem,f.pedido.texto,f.pedido.voz,f.voz_nome,f.pedido.idioma,f.pedido.velocidade,f.estado,f.criada])?;
    Ok(f)
}
pub fn enfileirar(s: &App, f: &Fala) -> Result<()> {
    s.ao_vivo.lock().insert(f.id.clone(), Arc::default());
    s.filas[usize::from(f.origem == "estudio")].send(f.id.clone())?;
    Ok(())
}
pub fn excluir(s: &App, db: &Connection, id: &str) -> Result<()> {
    if !id_valido(id) {
        return Err(recusar("Identificador inválido."));
    }
    db.prepare_cached("DELETE FROM geracoes WHERE id=?")?
        .execute([id])?;
    if let Some(p) = s.ao_vivo.lock().remove(id) {
        p.finalizar(true)
    }
    let _ = fs::remove_file(audio::caminho(s, id));
    Ok(())
}
pub async fn gerar(State(s): State<App>, Json(p): Json<Pedido>) -> Api<(Code, Json<Fala>)> {
    bloquear(move || {
        p.validar()?;
        s.vozes.obter(&p.voz)?;
        let db = s.db.lock();
        let f = inserir(&s, &db, p, "texto")?;
        enfileirar(&s, &f)?;
        Ok((Code::CREATED, Json(f)))
    })
    .await
}
pub async fn buscar(State(s): State<App>, Path(id): Path<String>) -> Api<Json<Fala>> {
    bloquear(move || Ok(Json(exigir(&s, &id)?))).await
}
#[derive(Deserialize)]
pub struct Exclusao {
    #[serde(default)]
    cancelar: bool,
}
pub async fn apagar(
    State(s): State<App>,
    Path(id): Path<String>,
    Query(q): Query<Exclusao>,
) -> Api<Code> {
    bloquear(move || {
        let db = s.db.lock();
        if q.cancelar && achar(&db, &id)?.is_some_and(|f| f.estado != "gerando") {
            return Err(conflito("A geração já terminou."));
        }
        excluir(&s, &db, &id)?;
        Ok(Code::NO_CONTENT)
    })
    .await
}
#[derive(Deserialize)]
pub struct Busca {
    #[serde(default)]
    busca: String,
    antes: Option<f64>,
    limite: Option<u32>,
}
pub async fn historico(State(s): State<App>, Query(b): Query<Busca>) -> Api<Json<Vec<Fala>>> {
    bloquear(move||{
        let limite=b.limite.unwrap_or(30);
        if !(1..=100).contains(&limite){return Err(recusar("O limite deve ser de 1 a 100."))}
        let db=s.db.lock();
        let mut stmt=db.prepare("SELECT * FROM geracoes WHERE origem='texto' AND estado!='erro'
            AND criada<?1 AND (?2='' OR instr(simples(texto),simples(?2))>0 OR instr(simples(voz_nome),simples(?2))>0)
            ORDER BY criada DESC LIMIT ?3")?;
        let linhas=stmt.query_map(params![b.antes.filter(|t|*t>0.).unwrap_or(agora()+1.),b.busca,limite],ler)?;
        Ok(Json(linhas.collect::<rusqlite::Result<_>>()?))
    }).await
}
pub async fn totais(State(s): State<App>) -> Api<Json<Value>> {
    bloquear(move||Ok(Json(s.db.lock().query_row("SELECT count(*),coalesce(sum(length(texto)),0),coalesce(sum(duracao),0) FROM geracoes WHERE estado='pronta' AND origem='texto'",[],|r|Ok(json!({"falas":r.get::<_,i64>(0)?,"letras":r.get::<_,i64>(1)?,"segundos":r.get::<_,f64>(2)?})))?))).await
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn recusa_pedidos_invalidos() {
        for corpo in [
            json!({"texto":"..."}),
            json!({"texto":"[pausa 2s]"}),
            json!({"texto":"https://exemplo.com"}),
            json!({"texto":"a".repeat(50001)}),
            json!({"texto":"Oi","idioma":"xx"}),
            json!({"input":"Oi","speed":2.1}),
        ] {
            let p: Pedido = serde_json::from_value(corpo).unwrap();
            assert!(p.validar().is_err());
        }
        let p: Pedido =
            serde_json::from_value(json!({"input":"Olá! [pausa 1s] Tudo bem?"})).unwrap();
        assert_eq!(p.voz, PADRAO);
        assert!(p.validar().is_ok());
    }

    #[test]
    fn reinicio_limpa_interrompidas_e_preserva_projetos() -> Result<()> {
        let pasta = tempfile::tempdir()?;
        let falas = pasta.path().join("falas");
        fs::create_dir(&falas)?;
        let db = abrir(pasta.path())?;
        let pronta = id();
        let salva = id();
        let interrompida = id();
        let solta = id();
        let erro = id();
        for (chave, origem, estado) in [
            (&pronta, "texto", "pronta"),
            (&salva, "estudio", "pronta"),
            (&interrompida, "texto", "gerando"),
            (&solta, "estudio", "pronta"),
            (&erro, "texto", "erro"),
        ] {
            db.execute("INSERT INTO geracoes (id,origem,texto,voz,voz_nome,idioma,velocidade,estado,criada)
                    VALUES (?,?, 'Água', 'pf_dora', 'Dora', 'pt-br', 1, ?, 1)",params![chave,origem,estado])?;
            fs::write(falas.join(format!("{chave}.wav")), b"teste")?;
        }
        db.execute(
            "INSERT INTO projetos VALUES (?, 'Livro','pt-br',?,1,1)",
            params![id(), json!([{"geracao":salva}]).to_string()],
        )?;
        drop(db);
        let db = abrir(pasta.path())?;
        for (chave, existe) in [
            (pronta, true),
            (salva, true),
            (interrompida, false),
            (solta, false),
            (erro, false),
        ] {
            assert_eq!(achar(&db, &chave)?.is_some(), existe);
            assert_eq!(falas.join(format!("{chave}.wav")).exists(), existe);
        }
        Ok(())
    }
}
