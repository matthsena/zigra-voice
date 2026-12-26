//! Recompõe prosa quebrada em colunas e mantém listas, versos e diálogos.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Corte {
    Nao,
    Sim,
    Minuscula,
    Maiuscula,
    Sobra,
}

fn corte(cima: &str, baixo: &str, largura: usize, minimo: usize) -> Corte {
    let n = cima.chars().count();
    let inicio = baixo.trim_start();
    let abrev = abreviacao(cima);
    if re!(r"^(?:(?:\d+|[a-z]|[ivx]+)[.)]\s|[\w ]{1,20}:\s)").is_match(inicio)
        || re!(r"^\s*#+\s").is_match(cima)
        || (!abrev && re!(r#"[.!?…।:;]["'”’)\]]*$"#).is_match(cima))
    {
        return Corte::Nao;
    }
    let Some(m) = re!(r#"^\s*["'“‘«(]*([\p{L}\p{N}])\S*"#).captures(baixo) else {
        return Corte::Nao;
    };
    let c = m[1].chars().next().unwrap();
    let ocupacao = (n + 1 + m[0].chars().count()) * 100 / largura;
    if n >= minimo && ocupacao >= 80 {
        if re!(r"(?i)\b(?:a|à|ao|aos|as|às|com|da|das|de|do|dos|e|em|entre|na|nas|no|nos|num|numa|o|os|ou|para|pela|pelo|por|que|sem|seu|sua|um|uma|and|at|by|for|from|in|of|or|the|to|with|del|el|en|la|las|los|y|au|aux|des|du|et|le|les|di|il)$|\p{L}-$").is_match(cima)
            || (abrev && (!c.is_uppercase() || re!(r"(?i)\b(?:[sd]ra?s?|srta|profa?|av)\.$").is_match(cima))) {
            return Corte::Sim;
        }
        if !c.is_uppercase() && !c.is_numeric() {
            return Corte::Minuscula;
        }
        if ocupacao >= 95 {
            return Corte::Maiuscula;
        }
    }
    if c.is_uppercase() || c.is_numeric() {
        Corte::Nao
    } else {
        Corte::Sobra
    }
}

fn hifen(a: &str, b: &str) -> bool {
    if re!(r"^(?:segunda|terça|quarta|quinta|sexta|bem|recém|pós|pré|ex|vice|co|guarda|self|well|twenty|thirty|peut|là)$").is_match(a)
        || matches!(b,"vous"|"nous") || (a.ends_with(['t','d']) && matches!(b,"il"|"ils"|"elle"|"elles")) {
        return true;
    }
    if !re!(r"^(?:se|me|te|lhes?|nos|vos|[ln]?[oa]s?)$").is_match(b) {
        return false;
    }
    if matches!(b, "o" | "a" | "os" | "as")
        || (re!(r"[aeio]u$|[áéêíóô]$|sse$|[aei]r$").is_match(a) && !(b == "te" && a.ends_with('r')))
    {
        return true;
    }
    let longa = a.chars().count() > 4 && !re!(r"[áâéêíóôú]").is_match(a);
    if matches!(b, "se" | "lhe" | "lhes") {
        return a.ends_with(['z', 'm']) || (longa && a.ends_with(['a', 'e']));
    }
    if b.starts_with('l') {
        return longa && a.ends_with('i');
    }
    b.starts_with('n') && (re!(r"m$|ão$|õe$").is_match(a) || (b == "nos" && a.ends_with("mo")))
}

fn juntar(linhas: &[&str]) -> String {
    if linhas.len() < 2 {
        return linhas.first().copied().unwrap_or("").into();
    }
    let largura = linhas.iter().map(|l| l.chars().count()).max().unwrap();
    let minimo = if linhas.len() > 3 { 30 } else { 40 };
    let cortes: Vec<_> = linhas
        .windows(2)
        .map(|p| corte(p[0], p[1], largura, minimo))
        .collect();
    let conta = |c| cortes.iter().filter(|&&x| x == c).count();
    let preenchidas = conta(Corte::Sim) + conta(Corte::Minuscula);
    let cortadas = cortes.len() - conta(Corte::Nao);
    let prosa = preenchidas >= 1.max(conta(Corte::Maiuscula)).max(4 * conta(Corte::Sobra))
        && (cortadas <= 1
            || linhas
                .iter()
                .zip(&cortes)
                .any(|(l, c)| *c != Corte::Nao && !l.ends_with(',')))
        && !linhas
            .iter()
            .flat_map(|l| l.chars())
            .find(|c| c.is_alphabetic())
            .is_some_and(char::is_lowercase)
        && linhas.iter().any(|l| {
            re!(r"[.!?…।](?:\s|$)")
                .find_iter(l)
                .any(|m| !abreviacao(l[..m.end()].trim_end()))
        });
    let mut s = linhas[0].to_owned();
    for (par, c) in linhas.windows(2).zip(cortes) {
        if c == Corte::Nao || (!prosa && c != Corte::Sim) {
            s.push('\n');
            s.push_str(par[1]);
            continue;
        }
        let baixo = par[1].trim_start();
        if let Some(m) = re!(r"(\p{L}+)-$").captures(par[0]) {
            if baixo.starts_with(char::is_lowercase)
                && let Some(p) = re!(r"^\w+").find(baixo)
                && !hifen(&m[1].to_lowercase(), &p.as_str().to_lowercase())
            {
                s.pop();
            }
        } else {
            s.push(' ');
        }
        s.push_str(baixo);
    }
    s
}

pub(super) fn juntar_linhas(t: &str) -> String {
    let t: String = t.nfc().collect();
    let t = re!(r"\r\n|[\r\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}]").replace_all(&t, "\n");
    let mut linhas = Vec::new();
    let mut saida = Vec::new();
    for l in t.lines().map(str::trim_end) {
        if l.is_empty() {
            if !linhas.is_empty() {
                saida.push(juntar(&linhas));
                linhas.clear();
            }
            saida.push(String::new());
        } else {
            linhas.push(l);
        }
    }
    if !linhas.is_empty() {
        saida.push(juntar(&linhas));
    }
    saida.join("\n")
}
