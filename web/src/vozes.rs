use super::*;
use std::cell::Cell;

#[derive(Deserialize)]
struct Voz {
    id: String,
    nome: String,
    tipo: String,
    origem: Option<String>,
    genero: Option<String>,
    nota: Option<String>,
    criada: f64,
    tem_gravacao: bool,
    partes: Option<Vec<Value>>,
    assinatura: Vec<f32>,
}
thread_local! {
    static VOZES:RefCell<Vec<Voz>>=const{RefCell::new(Vec::new())};
    static DESTINO:RefCell<String>=const{RefCell::new(String::new())};
    static FILTRO:RefCell<String>=const{RefCell::new(String::new())};
    static PARTES:RefCell<Vec<(String,u8)>>=const{RefCell::new(Vec::new())};
    static ARQUIVO:RefCell<Option<Blob>>=const{RefCell::new(None)};
    static GRAVADOR:RefCell<Option<MediaRecorder>>=const{RefCell::new(None)};
    static RELOGIO:RefCell<Option<gloo_timers::callback::Interval>>=const{RefCell::new(None)};
    static INICIO:Cell<f64>=const{Cell::new(0.)};
}
pub async fn carregar() -> Res {
    VOZES.set(get("/vozes").await?);
    Ok(())
}
fn consultar<T>(id: &str, f: impl FnOnce(&Voz) -> T) -> Option<T> {
    VOZES.with_borrow(|vs| vs.iter().find(|v| v.id == id).map(f))
}
pub const PADRAO: &str = "pf_dora*0.5 + af_heart*0.5";
pub fn atual() -> String {
    let id = ler("voz", PADRAO);
    if consultar(&id, |_| ()).is_some() {
        id
    } else {
        PADRAO.into()
    }
}
pub fn nascimento(id: &str) -> f64 {
    consultar(id, |v| v.criada).unwrap_or(0.)
}
pub fn nome(id: &str) -> String {
    consultar(id, |v| v.nome.clone()).unwrap_or_else(|| id.into())
}
pub fn opcoes() -> String {
    let atual = atual();
    VOZES.with_borrow(|vs| {
        vs.iter()
            .map(|v| {
                let rotulo = format!("{} · {}", v.nome, descricao(v));
                opcao(&v.id, &rotulo, v.id == atual)
            })
            .collect()
    })
}
pub fn orb(id: &str) -> String {
    let cor = match id {
        "pf_dora" => 0,
        "pm_alex" => 1,
        "pm_santa" => 2,
        "af_heart" => 3,
        _ => consultar(id, |v| {
            v.assinatura
                .iter()
                .take(5)
                .enumerate()
                .map(|(i, x)| (x.abs() * 100.) as usize * (i + 1))
                .sum::<usize>()
                % 8
        })
        .unwrap_or(4),
    };
    format!(r#"<span aria-hidden="true" class="orb c{cor}"></span>"#)
}
fn descricao(v: &Voz) -> String {
    if let Some(p) = &v.partes {
        return format!("Mistura de {} vozes", p.len());
    }
    if v.tipo == "clonada" {
        return "Voz clonada".into();
    }
    format!(
        "{} · {}",
        v.origem.as_deref().unwrap_or("Kokoro"),
        if v.genero.as_deref() == Some("feminina") {
            "Feminina"
        } else {
            "Masculina"
        }
    )
}
fn previa(id: &str) -> String {
    tocar("amostra", id, &format!("amostra:{id}"), "Ouvir amostra")
}
pub fn seletor() {
    let id = atual();
    html(
        "voz",
        &format!(
            r#"<div class="seletor voz"><button data-act="escolher" aria-label="Escolher voz">{}<span class="truncate">{}</span></button>{}<button class="icone" data-act="escolher" aria-label="Abrir biblioteca">{}</button></div>"#,
            orb(&id),
            esc(&nome(&id)),
            previa(&id),
            icon("chevron-down")
        ),
    );
    player::sincronizar()
}
pub fn destaques() {
    let itens = ["pf_dora", "pm_alex", "af_heart"]
        .into_iter()
        .filter_map(|id| consultar(id, |v| cartao(v, false, true, "")))
        .collect::<String>();
    html(
        "recentes",
        &format!(
            r#"{}<div class="grade">{itens}</div>"#,
            secao("Vozes em destaque", "/vozes", "Ver biblioteca")
        ),
    )
}
fn filtros() -> String {
    FILTRO.set(String::new());
    let itens = [
        ("", "Todas"),
        ("minhas", "Minhas vozes"),
        ("br", "Português"),
        ("feminina", "Femininas"),
        ("masculina", "Masculinas"),
    ]
    .into_iter()
    .map(|(id, n)| {
        format!(
            r#"<button class="{}" data-act="filtro" data-v="{id}">{n}</button>"#,
            if id.is_empty() { "ativo" } else { "" }
        )
    })
    .collect::<String>();
    format!(
        r#"{}<div class="filtros">{itens}</div><div id="lista-vozes"></div>"#,
        busca("busca-voz", "Buscar por nome ou idioma", "Buscar voz")
    )
}
pub fn biblioteca() {
    html(
        "pagina",
        &format!(
            r#"<div class="linha wrap"><h1>Biblioteca de vozes</h1><div class="acoes"><a class="btn" href="/misturar">{} Misturar</a><a class="btn primaria" href="/clonar">{} Clonar voz</a></div></div>
      <p class="sub">Todas as vozes podem falar português. O idioma de origem influencia o sotaque.</p>{}"#,
            icon("sliders-horizontal"),
            icon("mic"),
            filtros()
        ),
    );
    filtrar();
}
fn cartao(v: &Voz, modal: bool, destaque: bool, selecionada: &str) -> String {
    let id = esc(&v.id);
    let nome = esc(&v.nome);
    let a = if modal || destaque {
        "selecionar"
    } else {
        "usar"
    };
    let selecionada = v.id == selecionada;
    let extra = quando(!modal && !destaque, || {
        format!(
            r#"<div class="linha"><button class="leve" data-act="usar" data-v="{id}">{} {}</button><div class="acoes">{}{}{}</div></div>"#,
            if selecionada { "Em uso" } else { "Usar voz" },
            icon(if selecionada { "check" } else { "arrow-right" }),
            v.nota
                .as_ref()
                .map(|n| format!(
                    r#"<small title="Avaliação da Kokoro no idioma de origem">Nota {}</small>"#,
                    esc(n)
                ))
                .unwrap_or_default(),
            quando(v.tem_gravacao, || botao_v(
                "original",
                &v.id,
                "mic",
                "Ouvir gravação original"
            )),
            quando(v.tipo != "pronta", || botao_v(
                "excluir-voz",
                &v.id,
                "trash-2",
                "Excluir voz"
            ))
        )
    });
    format!(
        r#"<article class="{} cartao-voz"><div class="linha"><button class="nome-voz flex" data-act="{a}" data-v="{id}">{}<span class="flex"><strong class="truncate">{nome}</strong><small>{}</small></span></button>{}</div>{extra}</article>"#,
        if modal { "item-voz" } else { "card" },
        orb(&v.id),
        esc(&descricao(v)),
        previa(&v.id)
    )
}
pub fn filtrar() {
    let termo = valor("busca-voz").to_lowercase();
    let filtro = FILTRO.with_borrow(Clone::clone);
    for b in lista(".filtros button") {
        let _ = b
            .class_list()
            .toggle_with_force("ativo", attr(&b, "data-v") == filtro);
    }
    let modal = dialog().open();
    let mix = DESTINO.with_borrow(|d| d.starts_with("mix:"));
    let selecionada = atual();
    let cards = VOZES.with_borrow(|vozes| {
        vozes
            .iter()
            .filter(|v| {
                if mix && v.id.contains('+') {
                    return false;
                }
                let ok = match filtro.as_str() {
                    "minhas" => v.tipo != "pronta",
                    "br" => v.origem.as_deref() == Some("Português"),
                    "" => true,
                    _ => v.genero.as_deref() == Some(filtro.as_str()),
                };
                ok && format!("{} {} {}", v.nome, v.id, descricao(v))
                    .to_lowercase()
                    .contains(termo.trim())
            })
            .map(|v| cartao(v, modal, false, &selecionada))
            .collect::<String>()
    });
    el("lista-vozes").set_class_name(if modal { "rolagem" } else { "grade" });
    html(
        "lista-vozes",
        if cards.is_empty() {
            r#"<p class="vazio">Nenhuma voz encontrada.</p>"#
        } else {
            &cards
        },
    );
    player::sincronizar()
}
fn selecionar(id: &str) {
    let destino = if dialog().open() {
        DESTINO.with_borrow(Clone::clone)
    } else {
        String::new()
    };
    fechar();
    if let Some(i) = destino.strip_prefix("mix:") {
        PARTES.with_borrow_mut(|p| p[i.parse::<usize>().unwrap()].0 = id.to_string());
        misturador();
    } else if !destino.is_empty() {
        estudio::trocar(&destino, id)
    } else {
        guardar("voz", id);
        if pagina() == 0 { seletor() } else { ir("/") }
    }
}
fn formulario(titulo: &str, sub: &str, corpo: &str, acao: &str, botao: &str) {
    html(
        "pagina",
        &format!(
            r#"<h1>{titulo}</h1><p class="sub">{sub}</p>
      <section class="card formulario">
        <label>Nome da voz<input id="nome" maxlength="40" placeholder="Dê um nome à voz" autocomplete="off"></label>
        {corpo}
        <div class="linha wrap"><a href="/vozes" class="leve">{} Biblioteca de vozes</a><button id="criar" class="btn primaria" data-act="{acao}">{} {botao}</button></div>
      </section>"#,
            icon("arrow-left"),
            icon("plus")
        ),
    )
}
pub fn mistura() {
    formulario(
        "Misturar vozes",
        "Combine de duas a quatro vozes e ajuste a participação de cada uma.",
        &format!(
            r#"
      <div id="mix"></div><button class="btn" data-act="adicionar-voz" id="adicionar">{} Adicionar voz</button>
      <label>Texto de teste<textarea maxlength="300" id="teste" rows="3">Olá! Esta é uma prévia de como a minha voz vai soar.</textarea></label>
      <button class="btn" data-track="teste" id="teste-play" data-act="testar" aria-label="Ouvir mistura">{}</button>"#,
            icon("plus"),
            icon("play")
        ),
        "salvar-mistura",
        "Salvar mistura",
    );
    PARTES.set(vec![("pf_dora".into(), 50), ("af_heart".into(), 50)]);
    misturador()
}
fn misturador() {
    let itens = PARTES.with_borrow(|p| {
        desativar("adicionar", p.len() == 4);
        p.iter().enumerate().map(|(i,(id,peso))| {
            let nome = esc(&nome(id));
            let remover = quando(p.len()>2, || botao_v("remover-voz",&i.to_string(),"x","Remover voz"));
            format!(r#"<div class="mix-row">
              <div class="acoes"><button class="btn flex" data-act="escolher" data-v="mix:{i}">{}<span class="truncate">{nome}</span>{}</button>{}</div>
              <input id="peso{i}" data-peso="{i}" aria-label="Peso de {nome}" type="range" min="1" max="100" value="{peso}">
              <output id="porcento{i}"></output>{remover}</div>"#,
              orb(id), icon("chevron-down"), previa(id))
        }).collect::<String>()
    });
    html("mix", &itens);
    pesos();
    player::sincronizar()
}
pub fn pesos() {
    PARTES.with_borrow_mut(|p| {
        for (i, (_, peso)) in p.iter_mut().enumerate() {
            *peso = input(&format!("peso{i}")).value_as_number() as u8
        }
        let total = p.iter().map(|x| x.1 as f32).sum::<f32>();
        for (i, (_, peso)) in p.iter().enumerate() {
            text(
                &format!("porcento{i}"),
                &format!("{:.0}%", *peso as f32 / total * 100.),
            );
            estilo(&format!("peso{i}"), "--nivel", &format!("{peso}%"))
        }
    });
    if player::chave() == "teste" {
        player::parar()
    }
}
pub fn clone() {
    formulario(
        "Clonar voz",
        "Crie uma cópia de uma voz a partir de uma gravação curta.",
        &format!(
            r#"
        <div id="preparo" hidden><label for="baixado" id="preparo-texto"></label><progress id="baixado" max="100"></progress></div>
        <div class="upload"><span class="grande">{}</span><h2>Áudio de referência</h2>
        <p>Fale por 10 a 30 segundos, perto do microfone, em um lugar silencioso e sem música.<br>A voz criada imita também o tom e o ritmo da gravação.<br>MP3, WAV, M4A ou WebM · Até 60 MB</p>
        <div class="acoes wrap"><button data-act="gravar" id="gravar" class="btn">{} Gravar voz</button>
        <label class="btn" id="enviar-label">{} Selecionar arquivo<input type="file" accept="audio/*,.webm,.m4a" id="referencia"></label></div>
        <div id="amostra" hidden><div class="linha"><span class="truncate" id="arquivo"></span>{}</div><audio controls id="previa"></audio></div></div>
        <label class="check"><input id="autorizado" type="checkbox">Confirmo que a voz é minha ou que tenho autorização para cloná-la.</label>"#,
            icon("mic"),
            icon("mic"),
            icon("upload"),
            botao("limpar-audio", "x", "Remover gravação")
        ),
        "clonar",
        "Clonar voz",
    );
    spawn_local(acompanhar_preparo())
}
/// Mostra o download do modelo de clonagem até ele terminar.
async fn acompanhar_preparo() {
    loop {
        let estado = get::<Value>("/saude").await.unwrap_or_default();
        if !existe("preparo") {
            return;
        }
        let e = &estado["clonagem"];
        mostrar("preparo", e["pronta"] == false);
        if e["pronta"] == true {
            return;
        }
        let progresso = e["progresso"].as_u64().unwrap_or(0);
        alternar("baixado", "hidden", e["erro"] != "");
        let _ = el("baixado").set_attribute("value", &progresso.to_string());
        text(
            "preparo-texto",
            &if e["erro"] != "" {
                "Não consegui baixar o modelo de clonagem. Confira a internet e o espaço em disco e reinicie o Zigra Voice.".into()
            } else if progresso == 99 {
                "Preparando o modelo de clonagem…".into()
            } else {
                let gigas = format!("{:.1}", e["gigas"].as_f64().unwrap_or(0.)).replace('.', ",");
                format!(
                    "Baixando o modelo de clonagem: {progresso}% de {gigas} GB. Isso acontece uma única vez."
                )
            },
        );
        TimeoutFuture::new(2000).await;
    }
}
fn referencia(blob: Option<Blob>, nome: &str) {
    let a = el("previa").unchecked_into::<HtmlAudioElement>();
    if a.src().starts_with("blob:") {
        let _ = Url::revoke_object_url(&a.src());
    }
    let _ = a.remove_attribute("src");
    mostrar("amostra", blob.is_some());
    text("arquivo", nome);
    if let Some(b) = &blob
        && let Ok(url) = Url::create_object_url_with_blob(b)
    {
        a.set_src(&url)
    }
    ARQUIVO.set(blob);
    set("referencia", "")
}
pub fn arquivo() {
    if let Some(f) = input("referencia").files().and_then(|l| l.get(0)) {
        if f.size() > 60. * 1024. * 1024. {
            aviso("O limite é 60 MB.");
            return;
        }
        let nome = f.name();
        referencia(Some(f.into()), &nome)
    }
}
fn soltar_microfone(stream: &MediaStream) {
    for track in stream.get_tracks() {
        track.unchecked_into::<MediaStreamTrack>().stop()
    }
}
fn parar_gravacao() {
    RELOGIO.set(None);
    if let Some(r) = GRAVADOR.take() {
        let _ = r.stop();
        soltar_microfone(&r.stream());
    }
    desativar("referencia", false);
    desativar("criar", false);
    html("gravar", &format!("{} Gravar voz", icon("mic")));
}
async fn gravar() -> Res {
    if GRAVADOR.with_borrow(Option::is_some) {
        parar_gravacao();
        return Ok(());
    }
    let opts = MediaStreamConstraints::new();
    // Os filtros de chamada do navegador mudam o timbre; o servidor limpa o ruído.
    let som = MediaTrackConstraints::new();
    som.set_echo_cancellation_bool(false);
    som.set_noise_suppression_bool(false);
    opts.set_audio_media_track_constraints(&som);
    let dispositivos = win()
        .navigator()
        .media_devices()
        .map_err(|_| "Microfone indisponível.")?;
    let promise = dispositivos
        .get_user_media_with_constraints(&opts)
        .map_err(|_| "Microfone indisponível.")?;
    let stream = JsFuture::from(promise)
        .await
        .map_err(|_| "Permita o acesso ao microfone ou escolha um arquivo.")?
        .unchecked_into::<MediaStream>();
    let rec = MediaRecorder::new_with_media_stream(&stream).map_err(|_| {
        soltar_microfone(&stream);
        "Navegador incompatível com a gravação."
    })?;
    player::parar();
    let _ = el("previa").unchecked_into::<HtmlAudioElement>().pause();
    let fn_dados = Closure::once_into_js(move |e: BlobEvent| {
        if let Some(b) = e.data() {
            referencia(Some(b), "Gravação do microfone")
        }
    });
    rec.set_ondataavailable(Some(fn_dados.unchecked_ref()));
    GRAVADOR.set(Some(rec.clone()));
    if rec.start().is_err() {
        parar_gravacao();
        return Err("Falha ao iniciar gravação.".into());
    }
    desativar("referencia", true);
    desativar("criar", true);
    INICIO.set(js_sys::Date::now());
    html("gravar", "Parar · 00:00");
    RELOGIO.set(Some(gloo_timers::callback::Interval::new(300, || {
        let t = (js_sys::Date::now() - INICIO.get()) / 1000.;
        text("gravar", &format!("Parar · {}", duracao(t)));
        if t >= 30. {
            parar_gravacao()
        }
    })));
    Ok(())
}
async fn criar(clone: bool) -> Res {
    let nome = valor("nome");
    if nome.trim().is_empty() {
        return Err("Dê um nome à voz.".into());
    }
    let r: Res<Voz> = if clone {
        let blob = ARQUIVO
            .with_borrow(Clone::clone)
            .ok_or("Grave ou selecione um áudio.")?;
        if !input("autorizado").checked() {
            return Err("Confirme a autorização para clonar essa voz.".into());
        }
        let f = FormData::new().unwrap();
        f.append_with_str("nome", &nome).unwrap();
        f.append_with_str("autorizado", "true").unwrap();
        f.append_with_blob_and_filename("audio", &blob, "audio")
            .unwrap();
        let req = pedido("POST", None);
        req.set_body(&f);
        enviar("/vozes/clonar", &req).await
    } else {
        let partes = PARTES.with_borrow(|p| {
            let total = p.iter().map(|x| f64::from(x.1)).sum::<f64>();
            p.iter()
                .map(|(id, peso)| json!({"voz":id,"peso":f64::from(*peso)/total}))
                .collect::<Vec<_>>()
        });
        post("/vozes/misturar", &json!({"nome":nome,"partes":partes})).await
    };
    let voz = r?;
    guardar("voz", &voz.id);
    ir("/vozes");
    Ok(())
}
pub async fn acao(a: &str, v: &str) -> Res {
    match a {
        "escolher" => {
            DESTINO.set(v.into());
            modal("Escolher voz", &filtros());
            filtrar();
            let _ = input("busca-voz").focus();
        }
        "filtro" => {
            FILTRO.set(v.into());
            filtrar()
        }
        "usar" | "selecionar" => selecionar(v),
        "amostra" | "original" => {
            let (tipo, legenda) = if a == "original" {
                ("gravacao", "Gravação original")
            } else {
                ("amostra", "Amostra de voz")
            };
            let caminho = format!("/api/vozes/{tipo}?voz={}&v={}", url(v), nascimento(v));
            player::amostra(&format!("{tipo}:{v}"), &caminho, &nome(v), legenda)
        }
        "excluir-voz" => {
            let mensagem = format!(
                "Excluir a voz {v}? Ela também será removida do Super Fone. As falas geradas serão mantidas."
            );
            if confirmar(&mensagem) {
                apagar(&format!("/vozes?voz={}", url(v))).await?;
                if atual() == v {
                    guardar("voz", PADRAO)
                }
                if [format!("amostra:{v}"), format!("gravacao:{v}")].contains(&player::chave()) {
                    player::parar()
                }
                carregar().await?;
                filtrar()
            }
        }
        "adicionar-voz" => {
            PARTES.with_borrow_mut(|p| {
                if p.len() < 4 {
                    let voz = if p.len() == 2 { "pm_alex" } else { "bf_emma" };
                    p.push((voz.into(), 50))
                }
            });
            misturador()
        }
        "remover-voz" => {
            PARTES.with_borrow_mut(|p| p.remove(v.parse().unwrap()));
            misturador()
        }
        "testar" => {
            let expr = PARTES.with_borrow(|p| {
                p.iter()
                    .map(|(id, w)| format!("{id}*{w}"))
                    .collect::<Vec<_>>()
                    .join(" + ")
            });
            let texto = valor("teste");
            let caminho = format!(
                "/api/vozes/amostra?voz={}&texto={}",
                url(&expr),
                url(&texto)
            );
            let audio = el("audio").unchecked_into::<HtmlAudioElement>();
            if player::chave() == "teste" && !audio.src().ends_with(&caminho) {
                player::parar()
            }
            player::amostra("teste", &caminho, "Prévia da mistura", &texto)
        }
        "salvar-mistura" | "clonar" => {
            desativar("criar", true);
            let anterior = el("criar").inner_html();
            text("criar", "Criando voz…");
            let r = criar(a == "clonar").await;
            html("criar", &anterior);
            desativar("criar", false);
            r?
        }
        "gravar" => {
            desativar("gravar", true);
            let r = gravar().await;
            desativar("gravar", false);
            r?
        }
        "limpar-audio" => referencia(None, ""),
        _ => (),
    }
    Ok(())
}
