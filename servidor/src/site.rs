//! O site compilado por build.rs, embutido no executável.
use super::*;
use axum::http::HeaderMap;

struct Arquivo {
    tipo: &'static str,
    etag: &'static str,
    puro: &'static [u8],
    gzip: Option<&'static [u8]>,
}
include!(concat!(env!("OUT_DIR"), "/site.rs"));

impl Arquivo {
    fn resposta(&self, h: &HeaderMap) -> Response {
        let contem = |nome, valor| {
            h.get(nome)
                .and_then(|v: &HeaderValue| v.to_str().ok())
                .is_some_and(|v| v.contains(valor))
        };
        let comuns = [(header::ETAG, self.etag), (header::VARY, "accept-encoding")];
        if contem(header::IF_NONE_MATCH, self.etag) {
            return (Code::NOT_MODIFIED, comuns).into_response();
        }
        let tipo = [(header::CONTENT_TYPE, self.tipo)];
        match self.gzip {
            Some(gzip) if contem(header::ACCEPT_ENCODING, "gzip") => {
                let codificacao = [(header::CONTENT_ENCODING, "gzip")];
                (comuns, tipo, codificacao, gzip).into_response()
            }
            _ => (comuns, tipo, self.puro).into_response(),
        }
    }
}

pub async fn pagina(h: HeaderMap) -> Response {
    INICIO.resposta(&h)
}
pub async fn estatico(Path(caminho): Path<String>, h: HeaderMap) -> Response {
    match ARQUIVOS.iter().find(|(nome, _)| *nome == caminho) {
        Some((_, arquivo)) => arquivo.resposta(&h),
        None => Code::NOT_FOUND.into_response(),
    }
}
