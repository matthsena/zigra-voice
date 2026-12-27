//! Transforma o texto nos símbolos que o modelo de linguagem lê.
use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const IDIOMA: &str = "[pt]";
const ESPACO: &str = "[SPACE]";
const DESCONHECIDO: &str = "[UNK]";

#[derive(Deserialize)]
struct Modelo {
    vocab: HashMap<String, i64>,
    merges: Vec<String>,
}
pub struct Leitor {
    ids: HashMap<String, i64>,
    fusoes: HashMap<String, usize>,
}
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
        #[derive(Deserialize)]
        struct Arquivo {
            model: Modelo,
        }
        let Arquivo { model } = serde_json::from_slice(&fs::read(caminho)?)?;
        for simbolo in [IDIOMA, ESPACO, DESCONHECIDO] {
            ensure!(model.vocab.contains_key(simbolo), "Falta {simbolo}");
        }
        Ok(Self {
            ids: model.vocab,
            fusoes: model.merges.into_iter().zip(0..).collect(),
        })
    }
    fn palavra(&self, palavra: &str, ids: &mut Vec<i64>) {
        let mut partes: Vec<String> = palavra.chars().map(String::from).collect();
        // Junta sempre o par que o treino juntou primeiro.
        while let Some((_, i)) = partes
            .windows(2)
            .enumerate()
            .filter_map(|(i, p)| Some((*self.fusoes.get(&p.join(" "))?, i)))
            .min()
        {
            let segunda = partes.remove(i + 1);
            partes[i].push_str(&segunda);
        }
        let desconhecido = self.ids[DESCONHECIDO];
        ids.extend(
            partes
                .iter()
                .map(|p| self.ids.get(p).copied().unwrap_or(desconhecido)),
        );
    }
    pub fn ler(&self, t: &str) -> Vec<i64> {
        static PALAVRAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" |\w+|[^\w\s]+").unwrap());
        let mut ids = vec![self.ids[IDIOMA]];
        for p in PALAVRAS.find_iter(&pontuar(t)) {
            if p.as_str() == " " {
                ids.push(self.ids[ESPACO]);
            } else {
                self.palavra(p.as_str(), &mut ids);
            }
        }
        ids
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
        let leitor = Leitor {
            ids: nomes.into_iter().map(String::from).zip(0..).collect(),
            fusoes: [("b c".into(), 0), ("a b".into(), 1), ("a bc".into(), 2)].into(),
        };
        assert_eq!(leitor.ler("abc ab x"), [0, 9, 7, 1, 6, 1, 2, 10]);
    }
}
