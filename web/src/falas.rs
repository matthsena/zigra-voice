use super::*;
use js_sys::Uint8Array;

#[derive(Deserialize, Clone)]
pub struct Fala {
    pub id: String,
    pub texto: String,
    pub voz_nome: String,
    pub voz: String,
    pub idioma: String,
    pub velocidade: f64,
    pub criada: f64,
    pub estado: String,
    pub erro: String,
    pub duracao: f64,
    pub picos: Vec<f32>,
}
const EXEMPLOS: [(&str, &str, &str); 3] = [
    (
        "História",
        "book-open",
        "Quando o sol se pôs sobre as muralhas de Ur, uma pequena luz apareceu no alto do templo. [pausa 1s] Pela primeira vez em mil anos, alguém havia acendido a lanterna.",
    ),
    (
        "Anúncio",
        "megaphone",
        "E se a sua próxima viagem começasse hoje? Conheça novos lugares, descubra sabores e volte com histórias para contar.",
    ),
    (
        "Podcast",
        "podcast",
        "Olá, seja bem-vindo a mais um episódio! Hoje vamos conversar sobre uma pergunta curiosa: por que a nossa voz parece tão diferente quando ouvimos uma gravação?",
    ),
];
thread_local! {
    static FALAS:RefCell<Vec<Fala>>=const{RefCell::new(Vec::new())};
    static TIMER:RefCell<Option<Timeout>>=const{RefCell::new(None)};
    static GERANDO:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub fn editor() {
    let exemplos = EXEMPLOS
        .iter()
        .enumerate()
        .map(|(n, (nome, i, _))| {
            format!(
                r#"<button data-act="exemplo" data-v="{n}">{} {nome}</button>"#,
                icon(i)
            )
        })
        .collect::<String>();
    html(
        "pagina",
        &format!(
            r#"
      <header class="capa"><h1>Texto para fala</h1><p>Transforme seu texto em áudio com vozes naturais.</p></header>
      <div class="mesa">
        <section class="card editor">
          <div class="linha ferramentas">
            <h2>{} Editor de texto</h2>
            <div class="acoes">
              <button data-act="importar" class="leve">{} Importar<span> texto</span></button>
              <input id="importar" type="file" accept=".txt,.md,text/plain" hidden>
              <i class="separador"></i>
              <button id="expandir" data-act="expandir" class="icone" title="Ampliar editor" aria-label="Ampliar editor">{}</button>
            </div>
          </div>
          <textarea id="texto" aria-label="Texto para a voz falar" maxlength="50000" placeholder="Digite ou cole seu texto aqui…"></textarea>
          <div class="modelos" id="exemplos"><span>Exemplos</span>{exemplos}</div>
          <div class="linha contagem"><button data-act="pausa" class="leve" title="Insira um segundo de silêncio. Edite o número para mudar a duração.">{} Inserir pausa</button><span id="contador"></span></div>
          <footer class="linha"><span id="estimativa"></span>
            <div class="acoes"><button id="cancelar" class="icone" data-act="cancelar" aria-label="Cancelar geração" title="Cancelar geração" hidden>{}</button>
            <button id="gerar" class="btn primaria" data-act="gerar" title="Ctrl + Enter">{} Gerar fala</button></div>
          </footer>
        </section>
        <section class="card ajustes">
          <div class="linha"><h2>{} Configurações</h2>{}</div>
          <div><h4>Voz</h4><div id="voz"></div></div>
          <div><label for="idioma">Idioma</label><div class="seletor"><span id="bandeira"></span><select id="idioma">{}</select>{}</div></div>
          <div><div class="linha"><label for="velocidade">Velocidade</label><output id="ritmo" for="velocidade"></output></div>
            <input type="range" min="0.5" max="2" step="0.05" id="velocidade"><div class="linha extremos"><span>0,5x</span><span>2x</span></div>
          </div>
        </section>
      </div>
      <section id="recentes"><div class="linha secao"><h2>Gerações recentes</h2><a class="mais" href="/historico">Ver histórico {}</a></div>
        <div id="falas"></div></section>"#,
            icon("text-align-start"),
            icon("upload"),
            icon("expand"),
            icon("timer"),
            icon("x"),
            icon("audio-lines"),
            icon("sliders-horizontal"),
            botao("reset", "rotate-ccw", "Restaurar configurações"),
            idioma(&ler("idioma", "pt-br")),
            icon("chevron-down"),
            icon("arrow-right")
        ),
    );
    set("velocidade", &ler("velocidade", "1"));
    set("texto", &ler("texto", ""));
    vozes::seletor();
    alterar();
    atualizar(false);
    let ativo = ler("gerando", "");
    if !ativo.is_empty() {
        ocupado(true);
        spawn_local(acompanhar(ativo))
    }
}
pub fn alterar() {
    let texto = valor("texto");
    let n = texto.encode_utf16().count();
    let ritmo = input("velocidade").value_as_number();
    let idioma = valor("idioma");
    guardar("texto", &texto);
    guardar("velocidade", &ritmo.to_string());
    guardar("idioma", &idioma);
    let conta = if n >= 1000 {
        format!("{}.{:03}", n / 1000, n % 1000)
    } else {
        n.to_string()
    };
    text("contador", &format!("{conta} / 50.000"));
    html(
        "estimativa",
        &format!(
            "{} {}",
            icon("clock-3"),
            if n == 0 {
                "00:00".into()
            } else {
                format!("≈ {}", duracao((n as f64 / 14. / ritmo).max(1.)))
            }
        ),
    );
    text("ritmo", &format!("{ritmo:.2}x").replace('.', ","));
    estilo(
        "velocidade",
        "--nivel",
        &format!("{}%", (ritmo - 0.5) / 1.5 * 100.),
    );
    el("bandeira").set_class_name(&format!("flag {idioma}"));
    mostrar("exemplos", n == 0);
}
fn ocupado(b: bool) {
    GERANDO.set(b);
    mostrar("cancelar", false);
    let _ = el("cancelar").remove_attribute("data-v");
    desativar("gerar", b);
    html(
        "gerar",
        if b {
            r#"<i class="spin"></i> Gerando…"#.to_owned()
        } else {
            format!("{} Gerar fala", icon("audio-lines"))
        }
        .as_str(),
    );
}
async fn gerar() -> Res {
    let texto = valor("texto");
    if texto.trim().is_empty() {
        let _ = area("texto").focus();
        return Err("Escreva um texto ou escolha um dos exemplos.".into());
    }
    if GERANDO.get() {
        return Ok(());
    }
    ocupado(true);
    let pedido = json!({
        "texto":texto,
        "velocidade":input("velocidade").value_as_number(),
        "idioma":valor("idioma"),
        "voz":vozes::atual()
    });
    let r = post::<Fala>("/geracoes", &pedido).await;
    let f = match r {
        Ok(f) => f,
        Err(e) => {
            ocupado(false);
            return Err(e);
        }
    };
    guardar("gerando", &f.id);
    player::fala(&f);
    atualizar(false);
    acompanhar(f.id).await;
    Ok(())
}
async fn acompanhar(id: String) {
    let _ = el("cancelar").set_attribute("data-v", &id);
    mostrar("cancelar", true);
    loop {
        TimeoutFuture::new(550).await;
        if attr(&el("cancelar"), "data-v") != id {
            return;
        }
        let resposta = get::<Fala>(&format!("/geracoes/{id}")).await;
        if attr(&el("cancelar"), "data-v") != id {
            return;
        }
        match resposta {
            Ok(f) if f.estado == "gerando" => continue,
            Ok(f) if f.estado == "pronta" => {
                guardar("gerado", &f.texto);
                player::pronta(&f);
            }
            Ok(f) => aviso(&f.erro),
            Err(e) => aviso(&e),
        }
        if ler("gerando", "") == id {
            guardar("gerando", "")
        }
        ocupado(false);
        atualizar(false);
        break;
    }
}
pub async fn importar(campo: &str) -> Res {
    let Some(f) = input(campo).files().and_then(|l| l.get(0)) else {
        return Ok(());
    };
    set(campo, "");
    if f.size() > 4_000_004. {
        return Err("Arquivo de texto grande demais. Divida o conteúdo em partes.".into());
    }
    let bytes = Uint8Array::new(
        &JsFuture::from(f.array_buffer())
            .await
            .map_err(|_| "Falha ao ler o arquivo.")?,
    );
    let cfg = TextDecoderOptions::new();
    cfg.set_fatal(true);
    let cod = if bytes.get_index(0) == 255 && bytes.get_index(1) == 254 {
        "utf-16le"
    } else {
        "utf-8"
    };
    let texto = TextDecoder::new_with_label_and_options(cod, &cfg)
        .and_then(|d| d.decode_with_js_u8_array(&bytes))
        .or_else(|_| TextDecoder::new_with_label("windows-1252")?.decode_with_js_u8_array(&bytes))
        .map_err(|_| "Não consegui decodificar o texto.")?;
    if campo == "livro" {
        if !existe("livro-texto") {
            return Ok(());
        }
        if texto.chars().count() > 1_000_000 {
            return Err("O limite é de 1 milhão de caracteres por projeto.".into());
        }
        set("livro-texto", &texto);
        if valor("titulo").trim().is_empty() {
            set(
                "titulo",
                f.name().rsplit_once('.').map(|a| a.0).unwrap_or("Projeto"),
            )
        }
    } else {
        if texto.encode_utf16().count() > 50_000 {
            return Err("O texto passa de 50.000 caracteres. Importe o arquivo no Estúdio.".into());
        }
        if !substituir() {
            return Ok(());
        }
        set("texto", &texto);
        alterar()
    }
    Ok(())
}
fn substituir() -> bool {
    let anterior = ler("texto", "");
    anterior.trim().is_empty()
        || anterior == ler("gerado", "")
        || win()
            .confirm_with_message("Substituir o texto atual do editor?")
            .unwrap_or(false)
}
pub fn historico() {
    html(
        "pagina",
        &format!(
            r#"<h1>Histórico</h1><p class="sub">Encontre, ouça e reutilize suas falas.</p>
        <div class="busca">{}<input type="search" placeholder="Buscar por texto ou voz" aria-label="Buscar no histórico" id="busca"></div>
        <div id="falas"></div><button class="btn centro" id="mais" data-act="mais" hidden>Mostrar mais</button>"#,
            icon("search")
        ),
    );
    atualizar(false)
}
pub fn buscar() {
    TIMER.set(Some(Timeout::new(200, || atualizar(false))))
}
fn atualizar(mais: bool) {
    spawn_local(async move {
        let home = pagina() == 0;
        let limite = if home { 4 } else { 30 };
        let busca = if home { String::new() } else { valor("busca") };
        let antes = if mais {
            FALAS.with_borrow(|f| f.last().map_or(0., |f| f.criada))
        } else {
            0.
        };
        let path = format!(
            "/geracoes?busca={}&limite={limite}&antes={antes}",
            url(&busca)
        );
        match get::<Vec<Fala>>(&path).await {
            Ok(novas) => {
                if !home && busca != valor("busca") {
                    return;
                }
                if !home {
                    mostrar("mais", novas.len() == limite)
                }
                let pendentes = FALAS.with_borrow_mut(|falas| {
                    if !mais {
                        falas.clear();
                    }
                    falas.extend(novas);
                    if falas.is_empty() && home {
                        vozes::destaques();
                        return false;
                    }
                    if home && !existe("falas") {
                        html(
                            "recentes",
                            &format!(
                                r#"<div class="linha secao"><h2>Gerações recentes</h2>
                            <a class="mais" href="/historico">Ver histórico {}</a></div>
                            <div id="falas"></div>"#,
                                icon("arrow-right")
                            ),
                        );
                    }
                    if falas.is_empty() {
                        html("falas", r#"<p class="vazio">Nenhuma fala encontrada.</p>"#)
                    } else {
                        let linhas = falas.iter().map(linha).collect::<String>();
                        html(
                            "falas",
                            &format!(r#"<div class="card lista-falas">{linhas}</div>"#),
                        )
                    }
                    falas.iter().any(|f| f.estado == "gerando")
                });
                player::sincronizar();
                if pendentes {
                    TIMER.set(Some(Timeout::new(1300, || atualizar(false))))
                }
            }
            Err(e) => aviso(&e),
        }
    })
}
fn linha(f: &Fala) -> String {
    let id = &f.id;
    let meta = if f.estado == "gerando" {
        "Gerando…".into()
    } else {
        data(f.criada)
    };
    let resumo = f.texto.chars().take(155).collect::<String>();
    format!(
        r#"<article class="fala">
        <button class="playbtn" data-act="tocar-fala" data-v="{id}" data-track="{id}" title="Ouvir fala" aria-label="Ouvir fala">{}</button>
        <div class="flex resumo"><button class="truncate" data-act="opcoes" data-v="{id}">{}</button><small>{} {} <i></i> {meta}</small></div>
        <button data-act="tocar-fala" class="onda" data-v="{id}" aria-label="Ouvir a partir deste ponto">{}</button>
        <span class="duracao">{}</span>
        {}{}
    </article>"#,
        icon("play"),
        esc(&resumo),
        vozes::orb(&f.voz),
        esc(&f.voz_nome),
        player::onda(&f.picos, 58),
        duracao(f.duracao),
        if f.estado == "pronta" {
            botao_v("baixar", id, "download", "Baixar áudio")
        } else {
            "<i class=\"spin\"></i>".into()
        },
        botao_v("opcoes", id, "ellipsis", "Opções da fala")
    )
}
pub fn obter(id: &str) -> Option<Fala> {
    FALAS.with_borrow(|fs| fs.iter().find(|f| f.id == id).cloned())
}
pub fn downloads(base: &str) -> String {
    ["mp3", "wav"]
        .iter()
        .map(|f| {
            format!(
                r#"<a class="btn" download href="{base}?formato={f}&amp;anexo=true">{} {}</a>"#,
                icon("download"),
                f.to_uppercase()
            )
        })
        .collect()
}
pub async fn acao(a: &str, v: &str) -> Res {
    match a {
        "gerar" => gerar().await?,
        "exemplo" => {
            let n = v.parse::<usize>().unwrap_or(0);
            set("texto", EXEMPLOS[n].2);
            alterar();
            let _ = area("texto").focus();
        }
        "pausa" => {
            let t = area("texto");
            let pos = t.selection_end().ok().flatten().unwrap_or_default();
            let p = if pos == 0 {
                "[pausa 1s] "
            } else {
                " [pausa 1s] "
            };
            if t.text_length() + p.len() as u32 <= 50_000 {
                let _ = t.set_range_text_with_start_and_end_and_mode(p, pos, pos, "end");
                let _ = t.focus();
                alterar()
            }
        }
        "importar" => clicar("importar"),
        "expandir" => {
            let b = el("app").class_list().toggle("ampliado").unwrap();
            html("expandir", &icon(if b { "shrink" } else { "expand" }));
            let _ = area("texto").focus();
        }
        "reset" => {
            guardar("voz", vozes::PADRAO);
            set("idioma", "pt-br");
            set("velocidade", "1");
            vozes::seletor();
            alterar();
            aviso("Configurações restauradas.")
        }
        "mais" => atualizar(true),
        "baixar" => modal(
            "Baixar áudio",
            &format!(
                r#"<div class="acoes">{}</div>"#,
                downloads(&format!("/api/geracoes/{v}/audio"))
            ),
        ),
        "opcoes" => {
            let f = obter(v).ok_or("Fala indisponível.")?;
            modal(
                &f.voz_nome,
                &format!(
                    r#"<p class="transcricao" id="transcricao">{}</p><div class="acoes wrap">
                <button class="btn" data-act="reutilizar" data-v="{v}">{} Reutilizar</button>{}
                {}{}</div>"#,
                    esc(&f.texto),
                    icon("rotate-ccw"),
                    botao_v("copiar", "transcricao", "copy", "Copiar texto"),
                    if f.estado == "pronta" {
                        downloads(&format!("/api/geracoes/{v}/audio"))
                    } else {
                        String::new()
                    },
                    botao_v("apagar", v, "trash-2", "Excluir fala")
                ),
            );
        }
        "reutilizar" => {
            let f = obter(v).ok_or("Fala indisponível.")?;
            if !substituir() {
                return Ok(());
            }
            guardar("texto", &f.texto);
            guardar("voz", &f.voz);
            guardar("velocidade", &f.velocidade.to_string());
            guardar("idioma", &f.idioma);
            ir("/")
        }
        "cancelar" | "apagar"
            if a == "cancelar"
                || win()
                    .confirm_with_message("Excluir esta fala e seu arquivo de áudio?")
                    .unwrap_or(false) =>
        {
            if pagina() == 0 && attr(&el("cancelar"), "data-v") == v {
                if ler("gerando", "") == v {
                    guardar("gerando", "")
                }
                ocupado(false);
            }
            if player::chave() == v {
                player::parar()
            }
            let query = if a == "cancelar" {
                "?cancelar=true"
            } else {
                ""
            };
            let resultado = apagar(&format!("/geracoes/{v}{query}")).await;
            fechar();
            atualizar(false);
            resultado?;
            if a == "cancelar" {
                aviso("Geração cancelada.")
            }
        }
        _ => (),
    }
    Ok(())
}
