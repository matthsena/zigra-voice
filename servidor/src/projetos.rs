use super::*;
use banco::{Fala, Pedido};
use rusqlite::{OptionalExtension, params};
use std::collections::HashSet;

#[derive(Serialize, Deserialize, PartialEq)]
struct Bloco {
    id: String,
    texto: String,
    voz: String,
    #[serde(default = "banco::normal")]
    velocidade: f64,
    #[serde(default)]
    geracao: Option<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Projeto {
    #[serde(default)]
    id: String,
    titulo: String,
    idioma: String,
    blocos: Vec<Bloco>,
    #[serde(default)]
    criado: f64,
    mudado: Option<f64>,
    #[serde(skip_deserializing)]
    falas: HashMap<String, Fala>,
}
const TITULO: usize = 120;
const CONFLITO: &str =
    "Este projeto mudou em outra aba. As suas alterações ainda não foram salvas.";
impl Projeto {
    fn ler(db: &Connection, id: &str) -> Result<Self> {
        let mut p = db
            .query_row(
                "SELECT titulo,idioma,blocos,criado,mudado FROM projetos WHERE id=?",
                [id],
                |r| {
                    let blocos = serde_json::from_str(&r.get::<_, String>(2)?).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            2,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?;
                    Ok(Self {
                        id: id.into(),
                        titulo: r.get(0)?,
                        idioma: r.get(1)?,
                        blocos,
                        criado: r.get(3)?,
                        mudado: r.get(4)?,
                        falas: HashMap::new(),
                    })
                },
            )
            .optional()?
            .ok_or_else(|| ausente("Esse projeto não existe mais."))?;
        for b in &p.blocos {
            if let Some(g) = &b.geracao
                && let Some(f) = banco::achar(db, g)?
            {
                p.falas.insert(g.clone(), f);
            }
        }
        Ok(p)
    }
    fn gravar(&mut self, db: &Connection) -> Result<()> {
        self.mudado = Some(agora());
        db.execute("INSERT INTO projetos(id,titulo,idioma,blocos,criado,mudado) VALUES (?,?,?,?,?,?) ON CONFLICT(id)
            DO UPDATE SET titulo=excluded.titulo,idioma=excluded.idioma,blocos=excluded.blocos,mudado=excluded.mudado",
            params![self.id,self.titulo,self.idioma,serde_json::to_string(&self.blocos)?,self.criado,self.mudado])?;
        Ok(())
    }
    fn atual(&self, s: &App, b: &Bloco) -> Option<&Fala> {
        self.falas.get(b.geracao.as_ref()?).filter(|f| {
            let p = &f.pedido;
            f.estado != "erro"
                && p.idioma == self.idioma
                && p.texto == b.texto
                && p.voz == b.voz
                && p.velocidade == b.velocidade
                && f.criada >= s.vozes.criada(&b.voz)
                && (f.estado == "gerando" || audio::caminho(s, &f.id).is_file())
        })
    }
}
#[derive(Deserialize)]
pub struct Novo {
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    texto: String,
    #[serde(default = "banco::padrao")]
    voz: String,
}
pub async fn novo(State(s): State<App>, Json(p): Json<Novo>) -> Api<(Code, Json<Projeto>)> {
    bloquear(move || {
        if p.texto.chars().count() > 1_000_000 {
            return Err(recusar("O campo texto passa do limite de 1000000 letras."));
        }
        if p.titulo.chars().count() > TITULO {
            return Err(recusar("Use até 120 caracteres no título."));
        }
        s.vozes.obter(&p.voz)?;
        let mut textos = if p.texto.is_empty() {
            vec![]
        } else {
            texto::em_blocos(&p.texto, banco::LETRAS, 2000)
        };
        if textos.is_empty() {
            textos.push(String::new())
        }
        let mut projeto = Projeto {
            id: id(),
            titulo: if p.titulo.trim().is_empty() {
                "Sem título".into()
            } else {
                p.titulo.trim().into()
            },
            criado: agora(),
            mudado: None,
            idioma: banco::pt(),
            falas: HashMap::new(),
            blocos: textos
                .into_iter()
                .map(|texto| Bloco {
                    id: id(),
                    texto,
                    voz: p.voz.clone(),
                    velocidade: 1.,
                    geracao: None,
                })
                .collect(),
        };
        projeto.gravar(&s.db.lock())?;
        Ok((Code::CREATED, Json(projeto)))
    })
    .await
}
pub async fn listar(State(s): State<App>) -> Api<Json<Vec<Value>>> {
    bloquear(move||{
        let db=s.db.lock();
        let mut stmt=db.prepare("SELECT id,titulo,mudado,json_array_length(blocos),
            (SELECT json_group_array(voz) FROM (SELECT DISTINCT json_extract(value,'$.voz') voz FROM json_each(p.blocos) LIMIT 5)),
            (SELECT coalesce(sum(duracao),0) FROM json_each(p.blocos) b JOIN geracoes g ON g.id=json_extract(b.value,'$.geracao'))
            FROM projetos p ORDER BY mudado DESC")?;
        let linhas=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"titulo":r.get::<_,String>(1)?,"mudado":r.get::<_,f64>(2)?,"blocos":r.get::<_,i64>(3)?,
            "vozes":serde_json::from_str::<Value>(&r.get::<_,String>(4)?).unwrap_or_default(),"duracao":r.get::<_,f64>(5)?})))?;
        Ok(Json(linhas.collect::<rusqlite::Result<_>>()?))
    }).await
}
pub async fn abrir(State(s): State<App>, Path(id): Path<String>) -> Api<Json<Projeto>> {
    bloquear(move || Ok(Json(Projeto::ler(&s.db.lock(), &id)?))).await
}
pub async fn salvar(
    State(s): State<App>,
    Path(id): Path<String>,
    Json(mut p): Json<Projeto>,
) -> Api<Json<Value>> {
    bloquear(move || {
        banco::validar_idioma(&p.idioma)?;
        let mut ids = HashSet::new();
        if p.titulo.chars().count() > TITULO
            || !(1..=10_000).contains(&p.blocos.len())
            || p.blocos.iter().any(|b| {
                b.id.is_empty()
                    || b.id.len() > 40
                    || !ids.insert(&b.id)
                    || b.texto.chars().count() > banco::LETRAS
                    || b.voz.chars().count() > 400
                    || !banco::ritmo_valido(b.velocidade)
            })
        {
            return Err(recusar("Verifique os blocos e o título do projeto."));
        }
        let db = s.db.lock();
        let antigo = Projeto::ler(&db, &id)?;
        // Só o servidor pode associar áudio a um bloco.
        let mapa: HashMap<_, _> = antigo.blocos.iter().map(|b| (&b.id, &b.geracao)).collect();
        for b in &mut p.blocos {
            b.geracao = mapa.get(&b.id).and_then(|g| (*g).clone());
        }
        let igual =
            antigo.blocos == p.blocos && antigo.idioma == p.idioma && antigo.titulo == p.titulo;
        if p.mudado.is_some() && p.mudado != antigo.mudado && !igual {
            return Err(conflito(CONFLITO));
        }
        let forcar = p.mudado.is_none();
        p.criado = antigo.criado;
        p.id = id;
        if igual {
            p.mudado = antigo.mudado;
        } else {
            p.gravar(&db)?
        }
        let mut ret = json!({"mudado":p.mudado});
        if forcar {
            ret["geracoes"] = json!(
                p.blocos
                    .iter()
                    .map(|b| (&b.id, &b.geracao))
                    .collect::<HashMap<_, _>>()
            );
            ret["falas"] = json!(
                p.blocos
                    .iter()
                    .filter_map(|b| b.geracao.as_ref())
                    .filter_map(|g| antigo.falas.get(g).map(|f| (g, f)))
                    .collect::<HashMap<_, _>>()
            );
        }
        Ok(Json(ret))
    })
    .await
}
#[derive(Deserialize)]
pub struct Gerar {
    mudado: Option<f64>,
    blocos: Option<HashSet<String>>,
}
pub async fn gerar(
    State(s): State<App>,
    Path(id): Path<String>,
    Json(q): Json<Gerar>,
) -> Api<Json<Value>> {
    bloquear(move||{
        let mut db=s.db.lock();
        let tx=db.transaction()?;
        let mut p=Projeto::ler(&tx,&id)?;
        if q.mudado.is_some() && q.mudado!=p.mudado{return Err(conflito(CONFLITO))}
        let mut validadas=HashSet::new();
        let mut erros=HashMap::new();
        let mut novas=vec![];
        let mut geracoes=HashMap::new();
        for i in 0..p.blocos.len(){
            let b=&p.blocos[i];
            if b.texto.trim().is_empty() || q.blocos.as_ref().is_some_and(|v|!v.contains(&b.id)) || p.atual(&s,b).is_some(){continue}
            if validadas.insert(b.voz.clone()) && let Err(e)=s.vozes.obter(&b.voz){erros.insert(b.voz.clone(),e.to_string());}
            if erros.contains_key(&b.voz){continue}
            if let Some(g)=&b.geracao && p.falas.get(g).is_some_and(|f|f.estado=="gerando"){banco::excluir(&s,&tx,g)?}
            let pedido=Pedido{texto:b.texto.clone(),voz:b.voz.clone(),idioma:p.idioma.clone(),velocidade:b.velocidade};
            let f=banco::inserir(&s,&tx,pedido,"estudio")?;
            geracoes.insert(b.id.clone(),f.id.clone());
            p.blocos[i].geracao=Some(f.id.clone());novas.push(f);
        }
        if !novas.is_empty(){p.gravar(&tx)?}
        tx.commit()?;
        for f in &novas{banco::enfileirar(&s,f)?}
        drop(db);
        Ok(Json(json!({"mudado":p.mudado,"geracoes":geracoes,"problema":erros.into_values().collect::<Vec<_>>().join(" "),
            "falas":novas.iter().map(|f|(&f.id,f)).collect::<HashMap<_,_>>()})))
    }).await
}
pub async fn apagar(State(s): State<App>, Path(id): Path<String>) -> Api<Code> {
    bloquear(move || {
        let mut db = s.db.lock();
        let tx = db.transaction()?;
        for g in Projeto::ler(&tx, &id)?.falas.keys() {
            banco::excluir(&s, &tx, g)?
        }
        tx.execute("DELETE FROM projetos WHERE id=?", [id])?;
        tx.commit()?;
        Ok(Code::NO_CONTENT)
    })
    .await
}
pub async fn exportar(
    State(s): State<App>,
    Path(id): Path<String>,
    Query(q): Query<audio::Formato>,
) -> Api<Response> {
    let (paths, nome) = bloquear(move || {
        let p = Projeto::ler(&s.db.lock(), &id)?;
        let mut paths = vec![];
        for b in p.blocos.iter().filter(|b| !b.texto.trim().is_empty()) {
            let f = p
                .atual(&s, b)
                .filter(|f| f.estado == "pronta")
                .ok_or_else(|| conflito("Gere todos os blocos antes de exportar."))?;
            paths.push(audio::caminho(&s, &f.id));
        }
        if paths.is_empty() {
            return Err(conflito("Escreva ao menos um bloco."));
        }
        Ok((paths, p.titulo))
    })
    .await?;
    audio::exportar(paths, q.formato.as_deref().unwrap_or("mp3"), Some(&nome)).await
}
