use super::*;
use falas::Fala;
use std::cell::Cell;

thread_local! {
    static CHAVE:RefCell<String>=const{RefCell::new(String::new())};
    static POSICAO:Cell<f64>=const{Cell::new(0.)};
    static FILA:RefCell<std::collections::VecDeque<Fala>>=const{RefCell::new(std::collections::VecDeque::new())};
}
pub fn chave() -> String {
    CHAVE.with_borrow(Clone::clone)
}
fn audio() -> HtmlAudioElement {
    el("audio").unchecked_into()
}
pub fn onda(picos: &[f32], n: usize) -> String {
    let mut d = String::new();
    for i in 0..n {
        let a = i * picos.len() / n;
        let b = ((i + 1) * picos.len() / n).max(a + 1).min(picos.len());
        let h = (picos[a..b].iter().copied().fold(0., f32::max).sqrt() * 14.)
            .round()
            .clamp(1., 14.) as i32;
        d.push_str(&format!("M{} {}v{}", i * 4 + 2, 16 - h, h * 2))
    }
    format!(
        r#"<svg aria-hidden="true" viewBox="0 0 {} 32" preserveAspectRatio="none"><path d="{d}" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2.3"/></svg>"#,
        n * 4
    )
}
pub fn iniciar() {
    for evento in [
        "playing",
        "pause",
        "waiting",
        "canplay",
        "loadedmetadata",
        "ended",
    ] {
        ouvir(&audio(), evento, move |_| {
            if evento == "loadedmetadata" && POSICAO.get() > 0. && audio().duration().is_finite() {
                audio().set_current_time(POSICAO.replace(0.) * audio().duration())
            }
            if evento == "ended"
                && let Some(f) = FILA.with_borrow_mut(|q| q.pop_front())
            {
                reproduzir(&f);
                return;
            }
            sincronizar();
            tempo();
        })
    }
    ouvir(&audio(), "timeupdate", |_| tempo());
    ouvir(&audio(), "error", |_| {
        if !chave().is_empty() {
            aviso("Não foi possível tocar o áudio. Confira o motor local.");
            parar()
        }
    });
}
fn tempo() {
    if !existe("tempo") {
        return;
    }
    let a = audio();
    let dur = a.duration();
    let proporcao = if dur.is_finite() && dur > 0. {
        a.current_time() / dur
    } else {
        0.
    };
    input("tempo").set_value_as_number(proporcao * 1000.);
    text("agora", &duracao(a.current_time()));
    text(
        "fim",
        if dur.is_finite() {
            duracao(dur)
        } else {
            "--:--".into()
        }
        .as_str(),
    );
    estilo("linha-tempo", "--tempo", &format!("{}%", proporcao * 100.))
}
pub fn sincronizar() {
    let a = audio();
    let id = chave();
    let ativo = !a.paused() && !id.is_empty();
    let seletor = if ativo { "[data-track]" } else { ".tocando" };
    for b in lista(seletor) {
        let tocando = ativo && attr(&b, "data-track") == id;
        if !tocando && !b.class_list().contains("tocando") {
            continue;
        }
        let _ = b.class_list().toggle_with_force("tocando", tocando);
        b.set_inner_html(&if tocando && a.ready_state() < 3 {
            r#"<i class="spin"></i>"#.into()
        } else {
            icon(if tocando { "pause" } else { "play" })
        });
        let _ = b.set_attribute("aria-label", if tocando { "Pausar" } else { "Ouvir" });
    }
}
fn alternar() {
    let a = audio();
    if a.paused() {
        if let Ok(p) = a.play() {
            spawn_local(async move {
                let _ = JsFuture::from(p).await;
            });
        }
    } else {
        let _ = a.pause();
    }
    sincronizar()
}
pub fn parar() {
    FILA.with_borrow_mut(|q| q.clear());
    POSICAO.set(0.);
    CHAVE.set(String::new());
    let a = audio();
    let _ = a.pause();
    let _ = a.remove_attribute("src");
    a.load();
    mostrar("player", false);
    classe("app", "tem-player", false);
    html("player", "");
    sincronizar();
}
fn abrir(id: &str, endereco: &str, nome: &str, sub: &str, picos: &[f32], download: bool) {
    if chave() == id {
        alternar();
        return;
    }
    CHAVE.set(id.to_string());
    let a = audio();
    a.set_src(endereco);
    let nome = esc(nome);
    let sub = esc(sub);
    html(
        "player",
        &format!(
            r#"
      <div class="identidade flex"><strong class="truncate">{nome}</strong><small class="truncate">{sub}</small></div>
      <div class="acoes">
        {}<button class="playbtn" data-act="tocar" data-track="{}" aria-label="Ouvir">{}</button>{}
      </div>
      <time id="agora">00:00</time><div id="linha-tempo" class="flex"><div id="grafico">{}</div><input type="range" id="tempo" aria-label="Posição" min="0" max="1000" value="0"></div><time id="fim">--:--</time>
      <button id="reproducao" class="leve" title="Velocidade de reprodução" data-act="ritmo">1x</button>
      <button id="som" class="icone" aria-label="Ativar ou silenciar som" data-act="volume">{}</button>
      <input type="range" aria-label="Volume" min="0" max="1" step="0.05" value="{}" id="volume-audio">
      <div id="baixar-atual">{}</div>{}"#,
            botao("voltar", "skip-back", "Voltar 10 segundos"),
            esc(id),
            icon("play"),
            botao("avancar", "skip-forward", "Avançar 10 segundos"),
            onda(picos, 115),
            icon(if a.muted() { "volume-x" } else { "volume-2" }),
            a.volume(),
            if download {
                botao_v("baixar", id, "download", "Baixar fala")
            } else {
                String::new()
            },
            botao("parar", "x", "Fechar reprodutor")
        ),
    );
    mostrar("player", true);
    classe("app", "tem-player", true);
    a.set_playback_rate(1.);
    alternar();
}
pub fn amostra(id: &str, endereco: &str, nome: &str, sub: &str) {
    FILA.with_borrow_mut(|q| q.clear());
    POSICAO.set(0.);
    abrir(id, endereco, nome, sub, &[], false)
}
fn reproduzir(f: &Fala) {
    let pronto = f.estado == "pronta";
    let url = format!(
        "/api/geracoes/{}/{}",
        f.id,
        if pronto { "audio" } else { "ao-vivo" }
    );
    abrir(
        &f.id,
        &url,
        &f.voz_nome,
        &f.texto.chars().take(80).collect::<String>(),
        &f.picos,
        pronto,
    )
}
pub fn fala(f: &Fala) {
    FILA.with_borrow_mut(|q| q.clear());
    POSICAO.set(0.);
    reproduzir(f)
}
pub fn ouvir_em(f: &Fala, posicao: f64) {
    FILA.with_borrow_mut(|q| q.clear());
    let a = audio();
    if chave() == f.id && a.duration().is_finite() && a.src().ends_with("/audio") {
        a.set_current_time(posicao * a.duration());
        if a.paused() {
            alternar();
        }
    } else {
        // Para buscar um ponto depois da transmissão, use o WAV com suporte a Range.
        CHAVE.set(String::new());
        POSICAO.set(posicao);
        reproduzir(f)
    }
}
pub fn sequencia(falas: Vec<Fala>) {
    parar();
    FILA.set(falas.into());
    if let Some(f) = FILA.with_borrow_mut(|q| q.pop_front()) {
        reproduzir(&f)
    }
}
pub fn pronta(f: &Fala) {
    if chave() == f.id {
        html("grafico", &onda(&f.picos, 115));
        html(
            "baixar-atual",
            &botao_v("baixar", &f.id, "download", "Baixar fala"),
        );
    }
}
pub fn controle(id: &str) {
    let v = input(id).value_as_number();
    let a = audio();
    if id == "tempo" {
        if a.duration().is_finite() {
            a.set_current_time(v / 1000. * a.duration())
        }
    } else {
        a.set_volume(v);
        a.set_muted(v == 0.);
        html(
            "som",
            &icon(if a.muted() { "volume-x" } else { "volume-2" }),
        )
    }
}
pub fn acao(act: &str, v: &str) -> Res {
    let a = audio();
    match act {
        "tocar-fala" => fala(&falas::obter(v).ok_or("Fala indisponível.")?),
        "tocar" => alternar(),
        "parar" => parar(),
        "ritmo" => {
            let r = if a.playback_rate() >= 2. {
                0.75
            } else {
                a.playback_rate() + 0.25
            };
            a.set_playback_rate(r);
            text("reproducao", &format!("{r}x").replace('.', ","))
        }
        "volume" => {
            if a.muted() && a.volume() == 0. {
                a.set_volume(1.);
                set("volume-audio", "1");
            }
            a.set_muted(!a.muted());
            html(
                "som",
                &icon(if a.muted() { "volume-x" } else { "volume-2" }),
            )
        }
        "avancar" | "voltar" => a.set_current_time(
            (a.current_time() + if act == "voltar" { -10. } else { 10. }).max(0.),
        ),
        _ => (),
    }
    Ok(())
}
