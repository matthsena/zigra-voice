use super::*;
use serde::de::DeserializeOwned;
pub fn win() -> Window {
    web_sys::window().unwrap()
}
pub fn doc() -> Document {
    win().document().unwrap()
}
pub fn el(id: &str) -> Element {
    doc()
        .get_element_by_id(id)
        .unwrap_or_else(|| panic!("Elemento ausente: {id}"))
}
pub fn existe(id: &str) -> bool {
    doc().get_element_by_id(id).is_some()
}
pub fn input(id: &str) -> HtmlInputElement {
    el(id).unchecked_into()
}
pub fn area(id: &str) -> HtmlTextAreaElement {
    el(id).unchecked_into()
}
pub fn valor(id: &str) -> String {
    input(id).value()
}
pub fn set(id: &str, v: &str) {
    input(id).set_value(v)
}
pub fn clicar(id: &str) {
    el(id).unchecked_into::<HtmlElement>().click()
}
pub fn attr(e: &Element, k: &str) -> String {
    e.get_attribute(k).unwrap_or_default()
}
pub fn html(id: &str, v: &str) {
    el(id).set_inner_html(v)
}
pub fn text(id: &str, v: &str) {
    el(id).set_text_content(Some(v))
}
pub fn classe(id: &str, k: &str, b: bool) {
    let _ = el(id).class_list().toggle_with_force(k, b);
}
pub fn alternar(id: &str, k: &str, b: bool) {
    let _ = el(id).toggle_attribute_with_force(k, b);
}
pub fn mostrar(id: &str, b: bool) {
    alternar(id, "hidden", !b)
}
pub fn desativar(id: &str, b: bool) {
    alternar(id, "disabled", b)
}
pub fn estilo(id: &str, k: &str, v: &str) {
    let _ = el(id)
        .unchecked_into::<HtmlElement>()
        .style()
        .set_property(k, v);
}
pub fn lista(sel: &str) -> Vec<Element> {
    let ns = doc().query_selector_all(sel).unwrap();
    (0..ns.length())
        .filter_map(|i| ns.item(i))
        .map(|n| n.unchecked_into())
        .collect()
}
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
pub fn url(s: &str) -> String {
    js_sys::encode_uri_component(s).into()
}
pub fn ir(path: &str) {
    let _ = win().location().set_href(path);
}
pub fn icon(n: &str) -> String {
    format!(
        r#"<svg class="ico {n}" aria-hidden="true" viewBox="0 0 24 24"><use href="/static/icons.svg#{n}"/></svg>"#
    )
}
pub fn botao(a: &str, i: &str, rotulo: &str) -> String {
    botao_v(a, "", i, rotulo)
}
pub fn botao_v(a: &str, v: &str, i: &str, rotulo: &str) -> String {
    format!(
        r#"<button class="icone" data-act="{a}" data-v="{}" title="{rotulo}" aria-label="{rotulo}">{}</button>"#,
        esc(v),
        icon(i)
    )
}
/// Botão que toca uma faixa e vira pausa enquanto ela está ativa.
pub fn tocar(a: &str, v: &str, faixa: &str, rotulo: &str) -> String {
    format!(
        r#"<button class="playbtn {a}" data-act="{a}" data-v="{}" data-track="{}" title="{rotulo}" aria-label="{rotulo}">{}</button>"#,
        esc(v),
        esc(faixa),
        icon("play")
    )
}
pub fn opcao(valor: &str, rotulo: &str, selecionada: bool) -> String {
    format!(
        r#"<option value="{}" {}>{}</option>"#,
        esc(valor),
        if selecionada { "selected" } else { "" },
        esc(rotulo)
    )
}
pub fn busca(id: &str, dica: &str, rotulo: &str) -> String {
    format!(
        r#"<div class="busca">{}<input type="search" placeholder="{dica}" aria-label="{rotulo}" id="{id}"></div>"#,
        icon("search")
    )
}
/// Título de uma seção com o link para a página completa.
pub fn secao(titulo: &str, href: &str, link: &str) -> String {
    format!(
        r#"<div class="linha secao"><h2>{titulo}</h2><a class="mais" href="{href}">{link} {}</a></div>"#,
        icon("arrow-right")
    )
}
/// HTML opcional.
pub fn quando(b: bool, html: impl FnOnce() -> String) -> String {
    b.then(html).unwrap_or_default()
}
pub fn dialog() -> HtmlDialogElement {
    el("dialog").unchecked_into()
}
pub fn fechar() {
    dialog().close();
}
pub fn modal(titulo: &str, corpo: &str) {
    html(
        "dialog",
        &format!(
            r#"<div class="linha"><h2 id="dialog-title">{}</h2>{}</div>{corpo}"#,
            esc(titulo),
            botao("fechar", "x", "Fechar")
        ),
    );
    if !dialog().open() {
        let _ = dialog().show_modal();
    }
}
thread_local! {static AVISO:RefCell<Option<Timeout>>=const{RefCell::new(None)};}
pub fn aviso(s: &str) {
    if dialog().open() {
        if !existe("erro-dialog") {
            let _ = el("dialog")
                .insert_adjacent_html("afterbegin", r#"<div id="erro-dialog" role="alert"></div>"#);
        }
        text("erro-dialog", s);
        return;
    }
    text("aviso", s);
    mostrar("aviso", true);
    AVISO.set(Some(Timeout::new(5000, || mostrar("aviso", false))));
}
pub fn confirmar(pergunta: &str) -> bool {
    win().confirm_with_message(pergunta).unwrap_or(false)
}
/// Executa sem esperar e mostra a falha, se houver.
pub fn tarefa(f: impl Future<Output = Res> + 'static) {
    spawn_local(async {
        if let Err(e) = f.await {
            aviso(&e)
        }
    })
}
pub fn ler(k: &str, padrao: &str) -> String {
    win()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(&format!("super-voz:{k}")).ok().flatten())
        .unwrap_or_else(|| padrao.to_string())
}
pub fn guardar(k: &str, v: &str) {
    if let Ok(Some(s)) = win().local_storage() {
        let _ = s.set_item(&format!("super-voz:{k}"), v);
    }
}
pub fn ouvir(t: &EventTarget, evento: &str, f: impl FnMut(Event) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(f);
    t.add_event_listener_with_callback(evento, cb.as_ref().unchecked_ref())
        .unwrap();
    cb.forget();
}
pub fn alvo(ev: &Event) -> Element {
    ev.target().unwrap().unchecked_into()
}
pub fn duracao(t: f64) -> String {
    let s = t.round() as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}
pub fn data(t: f64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(t * 1000.));
    let hj = js_sys::Date::new_0();
    let dia = if d.to_date_string() == hj.to_date_string() {
        "Hoje".into()
    } else {
        format!(
            "{:02}/{:02}/{}",
            d.get_date(),
            d.get_month() + 1,
            d.get_full_year()
        )
    };
    format!("{dia}, {:02}:{:02}", d.get_hours(), d.get_minutes())
}
pub fn pedido(metodo: &str, dados: Option<&Value>) -> RequestInit {
    let op = RequestInit::new();
    op.set_method(metodo);
    if let Some(d) = dados {
        let h = Headers::new().unwrap();
        h.set("content-type", "application/json").unwrap();
        op.set_headers(&h);
        op.set_body(&d.to_string().into());
    }
    op
}
pub async fn enviar<T: DeserializeOwned>(path: &str, op: &RequestInit) -> Res<T> {
    let r = JsFuture::from(win().fetch_with_str_and_init(&format!("/api{path}"), op))
        .await
        .map_err(|_| "O servidor local não respondeu.")?
        .unchecked_into::<Response>();
    let body = JsFuture::from(r.text().unwrap())
        .await
        .map_err(|_| "Resposta incompleta.")?
        .as_string()
        .unwrap_or_default();
    if !r.ok() {
        let v: Value = serde_json::from_str(&body).unwrap_or_default();
        return Err(v["detail"]
            .as_str()
            .unwrap_or("Não foi possível concluir o pedido.")
            .into());
    }
    serde_json::from_str(if body.is_empty() { "null" } else { &body })
        .map_err(|_| "Resposta inválida do servidor.".into())
}
pub async fn get<T: DeserializeOwned>(path: &str) -> Res<T> {
    enviar(path, &pedido("GET", None)).await
}
pub async fn post<T: DeserializeOwned>(path: &str, v: &Value) -> Res<T> {
    enviar(path, &pedido("POST", Some(v))).await
}
pub async fn apagar(path: &str) -> Res {
    enviar(path, &pedido("DELETE", None)).await
}
