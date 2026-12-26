use super::*;
use falas::Fala;
use std::{cell::Cell, collections::HashMap};

#[derive(Deserialize, Serialize, Clone)]
struct Bloco {
    id: String,
    texto: String,
    voz: String,
    velocidade: f64,
    #[serde(skip_serializing)]
    geracao: Option<String>,
}
#[derive(Deserialize, Serialize)]
struct Projeto {
    id: String,
    titulo: String,
    idioma: String,
    mudado: Option<f64>,
    blocos: Vec<Bloco>,
    #[serde(skip_serializing)]
    falas: HashMap<String, Fala>,
}
#[derive(Deserialize)]
struct Resposta {
    mudado: f64,
    #[serde(default)]
    geracoes: HashMap<String, Option<String>>,
    #[serde(default)]
    falas: HashMap<String, Fala>,
    #[serde(default)]
    problema: String,
}
thread_local! {
    static PROJETO:RefCell<Option<Projeto>>=const{RefCell::new(None)};
    static DIRTY:Cell<bool>=const{Cell::new(false)};
    static OCUPADO:Cell<bool>=const{Cell::new(false)};
    static CONFLITO:Cell<bool>=const{Cell::new(false)};
    static ESPERA:RefCell<Option<Timeout>>=const{RefCell::new(None)};
}
fn acessar<T>(f: impl FnOnce(&mut Projeto) -> T) -> T {
    PROJETO.with_borrow_mut(|p| f(p.as_mut().unwrap()))
}
impl Projeto {
    fn descartar_falas_antigas(&mut self) {
        let ativas = self
            .blocos
            .iter()
            .filter_map(|b| b.geracao.as_deref())
            .collect::<std::collections::HashSet<_>>();
        self.falas.retain(|id, _| ativas.contains(id.as_str()));
    }
    fn fala(&self, b: &Bloco) -> Option<&Fala> {
        self.falas.get(b.geracao.as_ref()?).filter(|f| {
            f.texto == b.texto
                && f.voz == b.voz
                && f.velocidade == b.velocidade
                && f.idioma == self.idioma
                && f.criada >= vozes::nascimento(&b.voz)
        })
    }
    fn fila(&self) -> Vec<Fala> {
        self.blocos
            .iter()
            .filter_map(|b| self.fala(b).cloned())
            .collect()
    }
    fn caminho(&self) -> String {
        format!("/projetos/{}", self.id)
    }
}
pub async fn abrir() -> Res {
    let path = win().location().pathname().unwrap_or_default();
    let Some(id) = path.strip_prefix("/estudio/") else {
        return projetos().await;
    };
    let p = get::<Projeto>(&format!("/projetos/{}", url(id))).await?;
    html(
        "pagina",
        &format!(
            r#"<div class="linha"><a href="/estudio" class="leve">{} Projetos</a><div class="acoes"><small id="salvo">Salvo</small><button class="btn" id="salvar" data-act="salvar">Salvar</button></div></div>
        <div id="conflito" hidden><p>O projeto mudou em outra aba.</p><div class="acoes wrap"><button class="btn" data-act="reabrir">Carregar versão salva</button><button class="btn" data-act="forcar">Manter esta versão</button></div></div>
        <div id="projeto">
          <input id="titulo" aria-label="Título do projeto" maxlength="120">
          <div class="acoes wrap barra-projeto"><button id="gerar-tudo" data-act="gerar-tudo" class="btn primaria">{} Gerar blocos</button>
            <button data-act="ouvir-tudo" id="ouvir-tudo" class="btn">{} Ouvir tudo</button>
            <button id="exportar" data-act="exportar" class="btn">{} Exportar</button>
            <button data-act="escolher" data-v="todos" class="btn">{} Voz de todos</button>
            <select id="lingua" aria-label="Idioma do projeto">{}</select></div>
          <div id="blocos"></div><button data-act="add" class="btn">{} Adicionar bloco</button>
        </div>"#,
            icon("arrow-left"),
            icon("audio-lines"),
            icon("list-music"),
            icon("download"),
            icon("mic"),
            idioma(&p.idioma),
            icon("plus")
        ),
    );
    set("titulo", &p.titulo);
    PROJETO.set(Some(p));
    desenhar();
    ouvir(&win(), "beforeunload", |ev| {
        if DIRTY.get() || OCUPADO.get() {
            ev.prevent_default()
        }
    });
    ouvir(&win(), "pagehide", |_| {
        if DIRTY.get() && !OCUPADO.get() && !CONFLITO.get() {
            let (path, dados) = acessar(|p| (p.caminho(), json!(p)));
            let op = pedido("PUT", Some(&dados));
            let _ = js_sys::Reflect::set(&op, &"keepalive".into(), &JsValue::TRUE);
            let _ = win().fetch_with_str_and_init(&format!("/api{path}"), &op);
        }
    });
    spawn_local(acompanhar());
    Ok(())
}
async fn projetos() -> Res {
    let projetos: Vec<Value> = get("/projetos").await?;
    let linhas=projetos.iter().map(|p|{
        let id=esc(p["id"].as_str().unwrap_or_default());
        let titulo=esc(p["titulo"].as_str().unwrap_or_default());
        let n=p["blocos"].as_u64().unwrap_or(0);
        format!(r#"<article class="card projeto"><a href="/estudio/{id}">{}<span class="flex"><strong class="truncate">{titulo}</strong><small>{n} {} · {} · {}</small></span></a>{}</article>"#,
            icon("book-open-text"),if n==1{"bloco"}else{"blocos"},duracao(p["duracao"].as_f64().unwrap_or(0.)),data(p["mudado"].as_f64().unwrap_or(0.)),botao_v("excluir-projeto",&id,"trash-2","Excluir projeto"))
    }).collect::<String>();
    html(
        "pagina",
        &format!(
            r#"<div class="linha wrap"><h1>Estúdio</h1><button class="btn primaria" data-act="novo">{} Novo projeto</button></div>
        <p class="sub">Organize seus textos em blocos, escolha a voz de cada um e exporte a narração completa.</p>
        {}"#,
            icon("plus"),
            if linhas.is_empty() {
                r#"<section class="card vazio"><h2>Crie seu primeiro projeto</h2><p>Comece com uma página em branco ou importe um arquivo de texto.</p><button class="btn" data-act="novo">Criar projeto</button></section>"#.into()
            } else {
                linhas
            }
        ),
    );
    Ok(())
}
fn linha(b: &Bloco, i: usize, n: usize) -> String {
    let x = i.to_string();
    let mut velocidades: Vec<_> = (10..=40).map(|x| f64::from(x) / 20.).collect();
    velocidades.push(b.velocidade);
    velocidades.sort_by(f64::total_cmp);
    velocidades.dedup();
    let op = velocidades
        .iter()
        .map(|v| {
            format!(
                r#"<option value="{v}" {}>{}x</option>"#,
                if *v == b.velocidade { "selected" } else { "" },
                v.to_string().replace('.', ",")
            )
        })
        .collect::<String>();
    format!(
        r#"<article class="card bloco"><div class="linha wrap"><div class="acoes"><button class="nome-voz" data-act="escolher" data-v="{i}">{}<span class="truncate">{}</span>{}</button>
      <select id="r{i}" aria-label="Velocidade do bloco {}">{op}</select></div><div class="acoes">{}{}{}{}</div></div>
      <textarea rows="2" id="b{i}" aria-label="Texto do bloco {}" maxlength="50000" placeholder="Escreva a fala deste bloco…">{}</textarea>
      <div class="linha"><small id="info{i}"></small><div id="tocar{i}"></div></div></article>"#,
        vozes::orb(&b.voz),
        esc(&vozes::nome(&b.voz)),
        icon("chevron-down"),
        i + 1,
        if i > 0 {
            botao_v("subir", &x, "arrow-up", "Subir bloco")
        } else {
            String::new()
        },
        if i + 1 < n {
            botao_v("descer", &x, "arrow-down", "Descer bloco")
        } else {
            String::new()
        },
        botao_v("add", &x, "plus", "Inserir bloco abaixo"),
        if n > 1 {
            botao_v("remover", &x, "trash-2", "Excluir bloco")
        } else {
            String::new()
        },
        i + 1,
        esc(&b.texto)
    )
}
fn desenhar() {
    html(
        "blocos",
        &acessar(|p| {
            p.blocos
                .iter()
                .enumerate()
                .map(|(i, b)| linha(b, i, p.blocos.len()))
                .collect::<String>()
        }),
    );
    estado(None)
}
// Só redesenhe os controles de blocos alterados. Um livro pode ter milhares.
fn estado(indices: Option<&[usize]>) {
    let mut faltam = 0;
    let mut gerando = 0;
    let mut com_texto = 0;
    acessar(|p| {
        for (i, b) in p.blocos.iter().enumerate() {
            let f = p.fala(b);
            let vazio = b.texto.trim().is_empty();
            if !vazio {
                com_texto += 1;
                match f.map(|f| f.estado.as_str()) {
                    Some("pronta") => (),
                    Some("gerando") => gerando += 1,
                    _ => faltam += 1,
                }
            }
            if indices.is_some_and(|ns| !ns.contains(&i)) {
                continue;
            }
            let (info, controle) = match f {
                Some(f) if f.estado == "pronta" => (
                    duracao(f.duracao),
                    format!(
                        r#"<button class="playbtn" data-act="ouvir-bloco" data-v="{i}" data-track="{}" aria-label="Ouvir bloco">{}</button>"#,
                        esc(&f.id),
                        icon("play")
                    ),
                ),
                Some(f) if f.estado == "gerando" => {
                    ("Gerando…".into(), r#"<i class="spin"></i>"#.into())
                }
                _ => (
                    f.map(|f| f.erro.clone())
                        .unwrap_or_else(|| format!("Bloco {}", i + 1)),
                    format!(
                        r#"<button class="leve" data-act="gerar-bloco" data-v="{i}" {}>{} Gerar bloco</button>"#,
                        if vazio { "disabled" } else { "" },
                        icon("audio-lines")
                    ),
                ),
            };
            text(&format!("info{i}"), &info);
            html(&format!("tocar{i}"), &controle);
        }
    });
    desativar("gerar-tudo", faltam == 0 || gerando > 0 || OCUPADO.get());
    text(
        "gerar-tudo",
        &if gerando > 0 {
            format!("Gerando… ({gerando})")
        } else if faltam > 0 {
            format!("Gerar {faltam} bloco{}", if faltam == 1 { "" } else { "s" })
        } else if com_texto > 0 {
            "Tudo gerado".into()
        } else {
            "Gerar blocos".into()
        },
    );
    let pronto = faltam + gerando == 0 && com_texto > 0;
    desativar("ouvir-tudo", !pronto);
    desativar("exportar", !pronto || DIRTY.get() || OCUPADO.get());
    player::sincronizar()
}
fn mudou() {
    DIRTY.set(true);
    if !CONFLITO.get() {
        text("salvo", "Salvando…");
        ESPERA.set(Some(Timeout::new(650, || {
            spawn_local(async {
                if let Err(e) = salvar(false, None).await {
                    aviso(&e)
                }
            })
        })))
    }
}
pub fn alterar(t: Element) {
    let id = t.id();
    let mut indice = None;
    acessar(|p| match id.as_str() {
        "titulo" => p.titulo = valor(&id),
        "lingua" => p.idioma = valor(&id),
        _ => {
            if let Ok(i) = id.get(1..).unwrap_or("").parse::<usize>() {
                indice = Some(i);
                if id.starts_with('b') {
                    p.blocos[i].texto = valor(&id)
                } else {
                    p.blocos[i].velocidade = valor(&id).parse().unwrap_or(1.)
                }
            }
        }
    });
    mudou();
    match indice {
        Some(i) => estado(Some(&[i])),
        None if id == "titulo" => desativar("exportar", true),
        None => estado(None),
    }
}
pub fn trocar(destino: &str, id: &str) {
    acessar(|p| {
        for (i, b) in p.blocos.iter_mut().enumerate() {
            if destino == "todos" || destino == i.to_string() {
                b.voz = id.into()
            }
        }
    });
    mudou();
    desenhar()
}
async fn acompanhar() {
    loop {
        TimeoutFuture::new(800).await;
        let fila = acessar(|p| {
            p.blocos
                .iter()
                .filter_map(|b| b.geracao.as_ref())
                .filter(|id| p.falas.get(*id).is_some_and(|f| f.estado == "gerando"))
                .take(6)
                .cloned()
                .collect::<Vec<_>>()
        });
        if fila.is_empty() {
            continue;
        }
        let mut alterados = vec![];
        for id in fila {
            match get::<Fala>(&format!("/geracoes/{id}")).await {
                Ok(f) if f.estado == "gerando" => continue,
                Ok(f) => {
                    if acessar(|p| p.falas.contains_key(&id)) {
                        alterados.push(id.clone());
                        acessar(|p| p.falas.insert(id, f));
                    }
                }
                Err(e) if e.contains("não existe") => {
                    acessar(|p| p.falas.remove(&id));
                    alterados.push(id);
                }
                Err(_) => break,
            }
        }
        if !alterados.is_empty() {
            let indices = acessar(|p| {
                p.blocos
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.geracao.as_ref().is_some_and(|id| alterados.contains(id)))
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            });
            estado(Some(&indices))
        }
    }
}
fn receber(r: Resposta) {
    acessar(|p| {
        p.mudado = Some(r.mudado);
        for b in &mut p.blocos {
            if let Some(g) = r.geracoes.get(&b.id) {
                b.geracao = g.clone()
            }
        }
        p.falas.extend(r.falas);
        p.descartar_falas_antigas();
    });
    if !r.problema.is_empty() {
        aviso(&r.problema)
    }
}
async fn salvar(forcar: bool, gerar: Option<String>) -> Res {
    ESPERA.set(None);
    while OCUPADO.get() {
        TimeoutFuture::new(60).await
    }
    if CONFLITO.get() && !forcar {
        return Err("Resolva o conflito antes de salvar.".into());
    }
    OCUPADO.set(true);
    let atualizar_blocos = forcar || gerar.is_some();
    desativar("salvar", true);
    desativar("gerar-tudo", true);
    let r: Res = async {
        let path = acessar(|p| p.caminho());
        if DIRTY.replace(false) || forcar {
            let mut dados = acessar(|p| json!(p));
            if forcar {
                dados["mudado"] = Value::Null
            }
            receber(enviar(&path, &pedido("PUT", Some(&dados))).await?);
        }
        if let Some(id) = gerar {
            let blocos = if id.is_empty() {
                Value::Null
            } else {
                json!([id])
            };
            let dados = acessar(|p| json!({"mudado":p.mudado,"blocos":blocos}));
            receber(post(&format!("{path}/gerar"), &dados).await?);
        }
        Ok(())
    }
    .await;
    OCUPADO.set(false);
    desativar("salvar", false);
    if let Err(e) = &r {
        DIRTY.set(true);
        CONFLITO.set(e.contains("outra aba"));
        text("salvo", "Não salvo")
    } else {
        CONFLITO.set(false);
        text("salvo", if DIRTY.get() { "Salvando…" } else { "Salvo" })
    }
    mostrar("conflito", CONFLITO.get());
    estado(if atualizar_blocos { None } else { Some(&[]) });
    r
}
pub async fn acao(a: &str, v: &str) -> Res {
    match a {
        "novo" => modal(
            "Novo projeto",
            &format!(
                r#"<label>Título<input id="titulo" placeholder="Sem título" maxlength="120"></label>
          <label>Voz inicial<select class="opcoes-voz" id="voz-projeto">{}</select></label>
          <label>Texto inicial (opcional)<textarea id="livro-texto" rows="5" maxlength="1000000" placeholder="Cole seu texto. Cada parágrafo vira um bloco."></textarea></label>
          <div class="linha wrap"><label class="btn">{} Importar texto<input type="file" id="livro" accept=".txt,.md,text/plain"></label>
          <button class="btn primaria" id="criar-projeto" data-act="criar-projeto">Criar projeto {}</button></div>"#,
                vozes::opcoes(),
                icon("upload"),
                icon("arrow-right")
            ),
        ),
        "criar-projeto" => {
            desativar("criar-projeto", true);
            let novo = json!({
                "titulo":valor("titulo"),
                "texto":valor("livro-texto"),
                "voz":valor("voz-projeto")
            });
            let r = post::<Value>("/projetos", &novo).await;
            if existe("criar-projeto") {
                desativar("criar-projeto", false)
            }
            ir(&format!("/estudio/{}", r?["id"].as_str().unwrap()))
        }
        "excluir-projeto" => {
            if win()
                .confirm_with_message("Excluir este projeto e os áudios de seus blocos?")
                .unwrap_or(false)
            {
                apagar(&format!("/projetos/{v}")).await?;
                projetos().await?
            }
        }
        "salvar" | "forcar" => salvar(a == "forcar", None).await?,
        "reabrir" => {
            DIRTY.set(false);
            let _ = win().location().reload();
        }
        "gerar-tudo" | "gerar-bloco" => {
            let alvo = if v.is_empty() {
                String::new()
            } else {
                acessar(|p| p.blocos[v.parse::<usize>().unwrap()].id.clone())
            };
            salvar(false, Some(alvo)).await?
        }
        "ouvir-tudo" => player::sequencia(acessar(|p| p.fila())),
        "exportar" => modal(
            "Exportar projeto",
            &format!(
                r#"<div class="acoes">{}</div>"#,
                falas::downloads(&acessar(|p| format!("/api{}/audio", p.caminho())))
            ),
        ),
        "ouvir-bloco" => {
            if let Some(f) = acessar(|p| p.fala(&p.blocos[v.parse::<usize>().unwrap()]).cloned()) {
                player::fala(&f)
            }
        }
        _ => {
            if a == "remover"
                && !win()
                    .confirm_with_message("Remover este bloco?")
                    .unwrap_or(false)
            {
                return Ok(());
            }
            let i = acessar(|p| {
                let i = v.parse::<usize>().unwrap_or(p.blocos.len() - 1);
                match a {
                    "subir" => p.blocos.swap(i, i - 1),
                    "descer" => p.blocos.swap(i, i + 1),
                    "remover" => {
                        p.blocos.remove(i);
                    }
                    "add" => {
                        let mut novo = p.blocos[i].clone();
                        novo.id = win().crypto().unwrap().random_uuid();
                        novo.texto.clear();
                        novo.geracao = None;
                        p.blocos.insert(i + 1, novo);
                    }
                    _ => (),
                }
                i
            });
            mudou();
            desenhar();
            if a == "add" {
                let _ = area(&format!("b{}", i + 1)).focus();
            }
        }
    }
    Ok(())
}
