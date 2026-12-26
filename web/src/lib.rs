mod dom;
mod estudio;
mod falas;
mod player;
mod vozes;

use dom::*;
use gloo_timers::{callback::Timeout, future::TimeoutFuture};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::*;
type Res<T = ()> = Result<T, String>;

const ROTAS: [(&str, &str, &str); 7] = [
    ("/", "Texto para fala", "audio-lines"),
    ("/estudio", "Estúdio", "book-open-text"),
    ("/historico", "Histórico", "history"),
    ("/vozes", "Biblioteca de vozes", "library"),
    ("/clonar", "Clonar voz", "mic"),
    ("/misturar", "Misturar vozes", "sliders-horizontal"),
    ("/api-local", "API local", "code-xml"),
];
const IDIOMAS: [(&str, &str); 7] = [
    ("pt-br", "Português (Brasil)"),
    ("en-us", "Inglês (EUA)"),
    ("en-gb", "Inglês (Reino Unido)"),
    ("es", "Espanhol"),
    ("fr-fr", "Francês"),
    ("it", "Italiano"),
    ("hi", "Hindi"),
];
fn idioma(selecionado: &str) -> String {
    IDIOMAS
        .iter()
        .map(|(k, v)| {
            format!(
                r#"<option value="{k}" {}>{v}</option>"#,
                if *k == selecionado { "selected" } else { "" }
            )
        })
        .collect()
}
fn pagina() -> usize {
    let path = win().location().pathname().unwrap_or_default();
    ROTAS
        .iter()
        .rposition(|r| path.starts_with(r.0))
        .unwrap_or(0)
}
fn estrutura() {
    let atual = pagina();
    let marca = r#"<a class="marca" href="/" aria-label="Zigra Voice"><img alt="Zigra" src="/static/zigra.svg"><span>Voice</span></a>"#;
    let item = |i: usize| {
        let (href, nome, icone) = ROTAS[i];
        format!(
            r#"<a href="{href}" title="{nome}" {}>{}<span>{nome}</span></a>"#,
            if i == atual {
                r#"aria-current="page""#
            } else {
                ""
            },
            icon(icone)
        )
    };
    let grupo = |r: std::ops::Range<usize>| r.map(item).collect::<String>();
    doc().set_title(&format!("{} · Zigra Voice", ROTAS[atual].1));
    html(
        "app",
        &format!(
            r#"
      <header id="movel">{marca}{}</header><div id="cortina" data-act="menu"></div>
      <aside>
        <div class="brandrow">{marca}{}<a href="/" class="mini" aria-label="Zigra Voice"><img alt="" src="/static/icon.svg"></a></div>
        <nav aria-label="Principal">
          <h3>Criação</h3>{}
          <h3>Vozes</h3>{}
          <h3>Desenvolvedor</h3>{}
        </nav>
        <div id="rodape">
          <button data-act="motor" id="motor" title="Estado do motor local">
            <span class="maquina">{}<i id="led"></i></span><span><strong id="status">Motor local</strong><small id="detalhe">Kokoro 1.0</small></span>{}
          </button>
        </div>
      </aside>
      <main><div id="pagina"></div></main>
      <section id="player" aria-label="Reprodutor" hidden></section>"#,
            botao("menu", "menu", "Abrir menu"),
            botao("menu", "panel-left", "Recolher ou expandir menu"),
            grupo(0..3),
            grupo(3..6),
            item(6),
            icon("cpu"),
            icon("chevron-right")
        ),
    );
    if ler("menu", "") == "compacto" {
        classe("app", "compacto", true)
    }
}
async fn saude() {
    loop {
        let resposta = get::<Value>("/saude").await;
        let (titulo, info, cor) = match resposta {
            Err(_) => ("Sem conexão", "Verifique o servidor", "erro"),
            Ok(ref s) if s["erro"] != "" => ("Falha no motor", "Ver detalhes", "erro"),
            Ok(ref s) if s["pronta"] == false => ("Carregando…", "Kokoro 1.0", "espera"),
            Ok(ref s) if s["carregada"] == false => ("Motor local", "Kokoro 1.0", ""),
            Ok(ref s) if s["na_placa"] == true => ("Motor local", "Kokoro 1.0 · GPU", ""),
            _ => ("Motor local", "Kokoro 1.0 · CPU", ""),
        };
        text("status", titulo);
        text("detalhe", info);
        el("led").set_class_name(cor);
        TimeoutFuture::new(if cor.is_empty() { 10000 } else { 1800 }).await;
    }
}
fn api_local() {
    let base = format!("{}/api/v1", win().location().origin().unwrap_or_default());
    html(
        "pagina",
        &format!(
            r#"
      <h1>API local</h1><p class="sub">Use o Zigra Voice em outros aplicativos neste computador.</p>
      <section class="card formulario api">
        <h2>Endereço da API</h2><div class="linha"><code class="flex" id="base">{}</code>{}</div>
        <h2>Gerar fala</h2><p>O endpoint de síntese aceita o formato da OpenAI. A resposta é o áudio em MP3, WAV ou PCM de 24 kHz.</p>
        <label>Voz do exemplo<select class="opcoes-voz" id="voz-api">{}</select></label>
        <div class="linha"><code class="flex" id="codigo-voz"></code>{}</div>
        <div class="linha wrap">
          <div class="filtros" role="group" aria-label="Linguagem do exemplo">
            <button data-act="codigo" data-v="curl">cURL</button>
            <button data-act="codigo" data-v="py">Python</button>
            <button data-act="codigo" data-v="js">JavaScript</button>
          </div>
          <button class="leve" data-act="copiar" data-v="exemplo-api">{} Copiar</button>
        </div>
        <pre id="exemplo-api"></pre>
        <p><code>input</code> aceita até 50.000 caracteres e pausas como <code>[pausa 1s]</code>. Escolha a saída em <code>response_format</code>: <code>mp3</code>, <code>wav</code> ou <code>pcm</code>.</p>
        <h2>Outros endpoints</h2><p><a href="/api/v1/audio/voices" target="_blank">GET /audio/voices ↗</a> — nomes e identificadores de voz</p>
        <p><a href="/api/v1/models" target="_blank">GET /models ↗</a> — modelos disponíveis</p>
        <p>Use <code>speed</code> de 0.5 a 2.0 e <code>language</code>: pt-br, en-us, en-gb, es, fr-fr, it ou hi. A API funciona sem chave em localhost.</p>
      </section>"#,
            esc(&base),
            botao_v("copiar", "base", "copy", "Copiar endereço"),
            vozes::opcoes(),
            botao_v("copiar", "codigo-voz", "copy", "Copiar código da voz"),
            icon("copy")
        ),
    );
    codigo("curl");
}
fn codigo(linguagem: &str) {
    let base = el("base").text_content().unwrap_or_default();
    let id = valor("voz-api");
    text("codigo-voz", &id);
    for b in lista("[data-act=codigo]") {
        let _ = b.set_attribute(
            "aria-pressed",
            if attr(&b, "data-v") == linguagem {
                "true"
            } else {
                "false"
            },
        );
    }
    let voz = json!(id).to_string();
    let exemplo = match linguagem {
        "py" => format!(
            r#"from openai import OpenAI

cliente = OpenAI(base_url="{base}", api_key="local")
with cliente.audio.speech.with_streaming_response.create(
    model="kokoro",
    voice={voz},
    input="Olá, mundo!",
) as resposta:
    resposta.stream_to_file("fala.mp3")"#
        ),
        "js" => format!(
            r#"import OpenAI from "openai";
import {{ writeFile }} from "node:fs/promises";

const cliente = new OpenAI({{ baseURL: "{base}", apiKey: "local" }});
const resposta = await cliente.audio.speech.create({{
  model: "kokoro",
  voice: {voz},
  input: "Olá, mundo!",
}});
await writeFile("fala.mp3", Buffer.from(await resposta.arrayBuffer()));"#
        ),
        _ => format!(
            r#"curl {base}/audio/speech \
  -H 'Content-Type: application/json' \
  -d '{{
    "model": "kokoro",
    "voice": {},
    "input": "Olá, mundo!",
    "response_format": "mp3"
  }}' \
  --output fala.mp3"#,
            voz.replace('\'', r#"'\''"#)
        ),
    };
    text("exemplo-api", &exemplo);
}
async fn acao(a: &str, v: &str) -> Res {
    match a {
        "menu" => {
            let movel = win().inner_width().unwrap().as_f64().unwrap() < 820.;
            let estado = el("app")
                .class_list()
                .toggle(if movel { "aberto" } else { "compacto" })
                .unwrap();
            if !movel {
                guardar("menu", if estado { "compacto" } else { "" })
            }
        }
        "fechar" => fechar(),
        "codigo" => codigo(v),
        "motor" => {
            let s = get::<Value>("/saude").await?;
            let detalhe = if s["erro"] != "" {
                s["erro"].as_str().unwrap_or_default()
            } else if s["carregada"] != true {
                "A Kokoro é carregada quando você pede uma fala. O modelo é liberado após um período sem uso."
            } else if s["na_placa"] == true {
                "A Kokoro está usando a placa de vídeo (CUDA)."
            } else {
                "A Kokoro está usando o processador (CPU)."
            };
            modal(
                "Motor local",
                &format!(
                    r#"<p>{}</p><p>Seus textos, áudios e vozes ficam neste computador.</p><a class="btn" href="/api-local">Ver API local {}</a>"#,
                    esc(detalhe),
                    icon("arrow-right")
                ),
            );
        }
        "copiar" => {
            JsFuture::from(
                win()
                    .navigator()
                    .clipboard()
                    .write_text(&el(v).text_content().unwrap_or_default()),
            )
            .await
            .map_err(|_| "O navegador bloqueou a cópia.")?;
            aviso("Copiado.")
        }
        "tocar" | "parar" | "tocar-fala" | "volume" | "avancar" | "voltar" | "ritmo" => {
            player::acao(a, v)?
        }
        "selecionar" | "amostra" | "original" | "escolher" | "usar" | "filtro" | "excluir-voz"
        | "salvar-mistura" | "adicionar-voz" | "remover-voz" | "testar" | "gravar" | "clonar"
        | "limpar-audio" => vozes::acao(a, v).await?,
        "novo" | "criar-projeto" | "excluir-projeto" | "add" | "subir" | "descer" | "remover"
        | "gerar-bloco" | "gerar-tudo" | "ouvir-tudo" | "ouvir-bloco" | "exportar" | "forcar"
        | "reabrir" | "salvar" => estudio::acao(a, v).await?,
        _ => falas::acao(a, v).await?,
    }
    Ok(())
}
fn eventos() {
    ouvir(&doc(), "click", |ev| {
        let Some(t) = ev.target().and_then(|x| x.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(alvo) = t.closest("[data-act]").ok().flatten() else {
            return;
        };
        if alvo.has_attribute("disabled") {
            return;
        }
        let a = attr(&alvo, "data-act");
        let v = attr(&alvo, "data-v");
        if alvo.class_list().contains("onda")
            && let Some(mouse) = ev.dyn_ref::<MouseEvent>()
            && mouse.detail() > 0
            && let Some(f) = falas::obter(&v)
            && f.estado == "pronta"
        {
            let rect = alvo.get_bounding_client_rect();
            let posicao = (mouse.client_x() as f64 - rect.left()) / rect.width();
            player::ouvir_em(&f, posicao.clamp(0., 1.));
            return;
        }
        spawn_local(async move {
            if let Err(e) = acao(&a, &v).await {
                aviso(&e)
            }
        });
    });
    ouvir(&doc(), "input", |ev| {
        let t = ev.target().unwrap().unchecked_into::<Element>();
        match t.id().as_str() {
            "texto" | "velocidade" | "idioma" => falas::alterar(),
            "busca" => falas::buscar(),
            "busca-voz" => vozes::filtrar(),
            "voz-api" => {
                if let Some(b) = lista("[data-act=codigo][aria-pressed=true]").first() {
                    codigo(&attr(b, "data-v"))
                }
            }
            "tempo" | "volume-audio" => player::controle(&t.id()),
            _ if t.has_attribute("data-peso") => vozes::pesos(),
            _ if t.closest("#projeto").ok().flatten().is_some() => estudio::alterar(t),
            _ => (),
        }
    });
    ouvir(&doc(), "change", |ev| {
        let t = ev.target().unwrap().unchecked_into::<Element>();
        match t.id().as_str() {
            "importar" | "livro" => spawn_local(async move {
                if let Err(e) = falas::importar(&t.id()).await {
                    aviso(&e)
                }
            }),
            "referencia" => vozes::arquivo(),
            _ => (),
        }
    });
    ouvir(&doc(), "keydown", |ev| {
        let e = ev.unchecked_into::<KeyboardEvent>();
        if e.key() == "Escape" && !dialog().open() {
            classe("app", "aberto", false);
            if el("app").class_list().contains("ampliado") {
                clicar("expandir")
            }
        }
        if e.ctrl_key() || e.meta_key() {
            if e.key() == "Enter" && pagina() == 0 && !dialog().open() {
                e.prevent_default();
                clicar("gerar")
            }
            if e.key() == "s" && existe("projeto") {
                e.prevent_default();
                clicar("salvar")
            }
        }
    });
    ouvir(&dialog(), "click", |e| {
        if e.target() == Some(dialog().into()) {
            let e = e.unchecked_into::<MouseEvent>();
            let b = dialog().get_bounding_client_rect();
            let (x, y) = (e.client_x() as f64, e.client_y() as f64);
            if x < b.left() || x > b.right() || y < b.top() || y > b.bottom() {
                fechar()
            }
        }
    });
    player::iniciar();
}
async fn abrir() -> Res {
    vozes::carregar().await?;
    match pagina() {
        0 => falas::editor(),
        1 => estudio::abrir().await?,
        2 => falas::historico(),
        3 => vozes::biblioteca(),
        4 => vozes::clone(),
        5 => vozes::mistura(),
        6 => api_local(),
        _ => (),
    }
    Ok(())
}
#[wasm_bindgen(start)]
pub fn iniciar() {
    estrutura();
    eventos();
    spawn_local(saude());
    spawn_local(async {
        if let Err(e) = abrir().await {
            html(
                "pagina",
                &format!(
                    r#"<h1>Não foi possível abrir</h1><p class="sub">{}</p><a class="btn" href="">Tentar novamente</a>"#,
                    esc(&e)
                ),
            );
        }
    })
}
