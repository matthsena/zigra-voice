//! Transforma o texto nos símbolos que o modelo de linguagem lê.
use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const IDIOMA: &str = "[pt]";
const ESPACO: &str = "[SPACE]";
const DESCONHECIDO: &str = "[UNK]";

pub struct Leitor(bpe::Bpe);
/// Pontuação e caixa como nas falas usadas para treinar o modelo.
fn pontuar(t: &str) -> String {
    let mut letras = t.trim().chars();
    let mut t: String = letras
        .next()
        .map(|c| c.to_uppercase().chain(letras).collect())
        .unwrap_or_default();
    for (de, para) in [
        ("...", ", "),
        ("…", ", "),
        (":", ","),
        (" - ", ", "),
        (" — ", ", "),
        (";", ", "),
        ("—", "-"),
        ("–", "-"),
        (" ,", ","),
        ("“", "\""),
        ("”", "\""),
        ("‘", "'"),
        ("’", "'"),
    ] {
        t = t.replace(de, para);
    }
    let mut t = texto::espacos(&t);
    if !t.ends_with(['.', '!', '?', '-', ',']) {
        t.push('.');
    }
    // Os acentos foram treinados como símbolos separados das letras.
    t.nfkd().collect()
}
impl Leitor {
    pub fn abrir(caminho: &Path) -> Result<Self> {
        let bpe = bpe::Bpe::abrir(caminho)?;
        for simbolo in [IDIOMA, ESPACO, DESCONHECIDO] {
            ensure!(bpe.ids.contains_key(simbolo), "Falta {simbolo}");
        }
        Ok(Self(bpe))
    }
    pub fn ler(&self, t: &str) -> Vec<i64> {
        static PALAVRAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" |\w+|[^\w\s]+").unwrap());
        let ids = &self.0.ids;
        let mut lidos = vec![ids[IDIOMA]];
        for p in PALAVRAS.find_iter(&pontuar(t)) {
            if p.as_str() == " " {
                lidos.push(ids[ESPACO]);
            } else {
                let partes = self.0.separar(p.as_str()).into_iter();
                lidos.extend(partes.map(|p| *ids.get(&p).unwrap_or(&ids[DESCONHECIDO])));
            }
        }
        lidos
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pontuacao_do_treino() {
        for (texto, esperado) in [
            ("oi", "Oi."),
            (
                "são três: um; dois… fim",
                "Sa\u{303}o tre\u{302}s, um, dois, fim.",
            ),
            ("“Veja” — disse ele", "\"Veja\", disse ele."),
            ("Já?", "Ja\u{301}?"),
        ] {
            assert_eq!(pontuar(texto), esperado);
        }
    }

    #[test]
    fn junta_pares_na_ordem_do_treino() {
        let nomes = [
            "[pt]", "[SPACE]", "[UNK]", "a", "b", "c", "ab", "bc", "abc", "A", ".",
        ];
        let leitor = Leitor(bpe::Bpe::novo(
            nomes.into_iter().map(String::from).zip(0..).collect(),
            ["b c", "a b", "a bc"].map(String::from).into(),
        ));
        assert_eq!(leitor.ler("abc ab x"), [0, 9, 7, 1, 6, 1, 2, 10]);
    }
}
