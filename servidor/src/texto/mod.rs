//! Segmentação por caracteres Unicode, preservando a pontuação da narração.
use anyhow::Result;
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

macro_rules! re {
    ($padrao:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($padrao).unwrap());
        &*R
    }};
}

mod espeak;
mod extenso;
mod linhas;
mod normalizar;
#[cfg(test)]
mod testes;

use linhas::juntar_linhas;

static PAUSA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:\[pausa\s+|<break\s+time=["'])([0-9]+(?:[.,][0-9]+)?)\s*(ms|s|seg|segundos?)?(?:\]|["']\s*/?>)"#).unwrap()
});
static SIMBOLOS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x{1f000}-\x{1faff}←-⇿⌀-⏿①-➿⤀-⥿⬀-⯿‼⁉⃣ℹ️]+").unwrap());

pub fn preparar(t: &str, idioma: &str) -> Result<String> {
    if t.is_empty() {
        return Ok(String::new());
    }
    espeak::fonemas(&normalizar::limpar(t, idioma)?, idioma)
}

/// Texto pronto para o modelo que lê letras, em partes que cabem em uma geração.
pub fn narrar(t: &str, idioma: &str) -> Result<Vec<String>> {
    let limpo = normalizar::limpar(t, idioma)?;
    let t = if idioma == "pt-br" {
        extenso::escrever(&limpo)
    } else if idioma.starts_with("en-") {
        extenso::ingles(&limpo)
    } else {
        limpo
    };
    let mut partes = vec![];
    partir(&t, 200, &mut partes);
    Ok(partes
        .into_iter()
        .filter(|p| p.chars().any(char::is_alphanumeric))
        .map(str::to_owned)
        .collect())
}

/// Reduz qualquer sequência de espaços a um só e apara as pontas.
pub fn espacos(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sem_links(t: &str) -> Cow<'_, str> {
    let limpo = re!(r"\[([^\[\]]+)\]\((?:[^()\n]|\([^()\n]*\))+\)").replace_all(t, "$1");
    match re!(r#"(?i)https?://\S*[^\s.,;:!?)\]>"'”’]"#).replace_all(&limpo, "") {
        Cow::Owned(s) => Cow::Owned(s),
        _ => limpo,
    }
}

pub fn tem_fala(t: &str) -> bool {
    let t = PAUSA.replace_all(t, " ");
    SIMBOLOS
        .replace_all(&sem_links(&t), "")
        .chars()
        .any(char::is_alphanumeric)
}

fn abreviacao(t: &str) -> bool {
    let inicio = t.char_indices().rev().nth(7).map_or(0, |(i, _)| i);
    re!(r"(?i)\b(?:sr|srs|sra|sras|srta|dr|drs|dra|dras|prof|profs|profa|eng|exmo|exma|sto|sta|jr|av|tel|cia|obs|art|arts|pág|págs|p|pp|fig|vol|cap|inc|séc|ap|apto|etc|ex|n|nº|pe|ltda|mr|mrs|ms|st|vs|gen|cf|sig|dott|avv|mm|mme|avda|uds?|डॉ|प्रो|[a-z]\.[a-z]|(?-i:[A-Z]))\.$")
        .is_match(&t[inicio..])
}

fn frases(t: &str, max: usize) -> Vec<&str> {
    let mut saida = vec![];
    let mut inicio = 0;
    for m in re!(r#"[.!?…।]+["'”’)\]]*\s+"#).find_iter(t) {
        if t.as_bytes()[m.start()] == b'.' && abreviacao(&t[inicio..=m.start()]) {
            continue;
        }
        let frase = t[inicio..m.end()].trim();
        if re!(r"^\d+\.$").is_match(frase) {
            continue;
        }
        partir(frase, max, &mut saida);
        inicio = m.end();
    }
    partir(t[inicio..].trim(), max, &mut saida);
    saida
}

// Evita medir todo o sufixo em cada corte, mesmo no caso de palavras enormes.
fn partir<'a>(mut t: &'a str, max: usize, partes: &mut Vec<&'a str>) {
    while let Some((fim, c)) = t.char_indices().nth(max) {
        let inicio = t.char_indices().nth(max / 3).unwrap().0;
        let cabe = &t[..fim + c.len_utf8()];
        let corte = [", ", "; ", ": "]
            .iter()
            .filter_map(|s| cabe[inicio..].rfind(s).map(|i| inicio + i + 1))
            .max()
            .or_else(|| cabe.rfind(' '))
            .filter(|&i| i > 0)
            .unwrap_or(fim);
        partes.push(t[..corte].trim_end());
        t = t[corte..].trim_start();
    }
    if !t.is_empty() {
        partes.push(t);
    }
}

fn paragrafo(t: &str, saida: &mut Vec<(String, f64)>) {
    let mut falas: Vec<String> = vec![];
    for frase in frases(t, 300) {
        let limite = if !saida.is_empty() || falas.len() > 1 {
            200
        } else {
            40
        };
        if let Some(ultima) = falas.last_mut() {
            let n = ultima.chars().count();
            // Une fragmentos curtos para manter a entonação da primeira frase.
            if n + frase.chars().count() < if n < 40 { 300 } else { limite } {
                ultima.push(' ');
                ultima.push_str(frase);
                continue;
            }
        }
        falas.push(frase.to_owned());
    }
    let n = saida.len();
    for fala in falas.into_iter().filter(|f| tem_fala(f)) {
        let terminou = re!(r#"[.!?…।]+["'”’)\]]*$"#).is_match(&fala);
        saida.push((fala, if terminou { 0.25 } else { 0.1 }));
    }
    if saida.len() > n {
        saida.last_mut().unwrap().1 = 0.6;
    }
}

pub fn separar_trechos(t: &str) -> Vec<(String, f64)> {
    let t = juntar_linhas(t);
    let mut saida = vec![];
    let mut inicio = 0;
    for pausa in PAUSA.captures_iter(&t).map(Some).chain([None]) {
        let n = saida.len();
        let fim = pausa
            .as_ref()
            .map_or(t.len(), |c| c.get(0).unwrap().start());
        for linha in sem_links(&t[inicio..fim]).lines() {
            paragrafo(linha, &mut saida);
        }
        if let Some(c) = pausa {
            inicio = c.get(0).unwrap().end();
            let mut s = c[1].replace(',', ".").parse::<f64>().unwrap_or_default();
            if c.get(2)
                .is_some_and(|m| m.as_str().eq_ignore_ascii_case("ms"))
            {
                s /= 1000.;
            }
            if saida.len() == n {
                saida.push((String::new(), 0.));
            }
            saida.last_mut().unwrap().1 = s.min(10.);
        } else if saida.len() > n {
            saida.last_mut().unwrap().1 = 0.;
        }
    }
    saida
}

fn agrupar(partes: &[impl AsRef<str>], max: usize, sep: char) -> Vec<String> {
    let mut grupos: Vec<String> = vec![];
    let mut n = 0;
    for parte in partes {
        let p = parte.as_ref();
        let tam = p.chars().count();
        if let Some(g) = grupos.last_mut()
            && n + tam < max
        {
            g.push(sep);
            g.push_str(p);
            n += tam + 1;
        } else {
            grupos.push(p.into());
            n = tam;
        }
    }
    grupos
}

pub fn em_blocos(t: &str, max: usize, quantidade: usize) -> Vec<String> {
    let mut blocos: Vec<String> = vec![];
    let mut falou = true;
    let mut n = 0;
    for linha in juntar_linhas(t).lines() {
        for p in agrupar(&frases(linha, max), max, ' ') {
            let fala = tem_fala(&p);
            let tam = p.chars().count();
            if let Some(b) = blocos.last_mut()
                && !(fala && falou)
                && n + tam < max
            {
                b.push('\n');
                b.push_str(&p);
                falou |= fala;
                n += tam + 1;
            } else {
                blocos.push(p);
                falou = fala;
                n = tam;
            }
        }
    }
    if blocos.len() <= quantidade {
        return blocos;
    }
    // Busca o menor tamanho que permita agrupar os parágrafos sem copiá-los a cada tentativa.
    let tamanhos: Vec<_> = blocos.iter().map(|s| s.chars().count()).collect();
    let (mut a, mut b) = (0, tamanhos.iter().sum::<usize>() + blocos.len());
    while a < b {
        let m = (a + b) / 2;
        let (mut usados, mut n) = (0, 0);
        for &tam in &tamanhos {
            if usados == 0 || n + tam >= m {
                usados += 1;
                n = tam;
            } else {
                n += tam + 1;
            }
        }
        if usados > quantidade {
            a = m + 1;
        } else {
            b = m;
        }
    }
    agrupar(&blocos, a, '\n')
}
