use super::*;

#[test]
fn normalizacao() {
    for l in include_str!("limpar.jsonl").lines() {
        let (t, idioma, esperado): (String, String, String) = serde_json::from_str(l).unwrap();
        assert_eq!(
            normalizar::limpar(&t, &idioma).unwrap(),
            esperado,
            "{idioma}: {t}"
        );
    }
}

#[test]
#[ignore = "baixa o eSpeak NG; use --include-ignored"]
fn pronuncia() {
    let mut erros = 0;
    for l in include_str!("fonemas.jsonl").lines() {
        let (t, idioma, esperado): (String, String, String) = serde_json::from_str(l).unwrap();
        let ipa = espeak::fonemas(&t, &idioma).unwrap();
        if ipa != esperado {
            if erros < 10 {
                eprintln!("{t}: {ipa:?} != {esperado:?}");
            }
            erros += 1;
        }
    }
    assert_eq!(erros, 0);
}

#[test]
fn quebras_de_linha() {
    for l in include_str!("juntar_linhas.jsonl").lines() {
        let (t, esperado): (String, String) = serde_json::from_str(l).unwrap();
        assert_eq!(juntar_linhas(&t), esperado, "{t}");
    }
}
#[test]
fn trechos_e_pausas() {
    for l in include_str!("separar_trechos.jsonl").lines() {
        let (t, esperado): (String, Vec<(String, f64)>) = serde_json::from_str(l).unwrap();
        assert_eq!(separar_trechos(&t), esperado, "{t}");
    }
    for t in ["", "😀", "①", "***", "[pausa 3s]", "https://a.b"] {
        assert!(!tem_fala(t));
    }
    for t in ["oi", "5", "é", "[pausa 1s] ah", "Veja https://a.b"] {
        assert!(tem_fala(t));
    }
}
#[test]
fn narracao_respeita_o_idioma() {
    assert_eq!(narrar("100 reais", "pt-br").unwrap(), ["cem reais"]);
    assert_eq!(narrar("Hello, world!", "en-us").unwrap(), ["Hello, world!"]);
    assert_eq!(narrar("100 reais", "en-us").unwrap(), ["one hundred reais"]);
    for (texto, esperado) in [
        ("The plane landed at 10.", "The plane landed at ten."),
        ("It cost $5 million.", "It cost five million dollars."),
        (
            "He was born in 1998.",
            "He was born in one thousand nine hundred ninety-eight.",
        ),
        ("The meeting is at 9:30.", "The meeting is at nine thirty."),
        (
            "Only 10% arrived at 8:05.",
            "Only ten percent arrived at eight oh five.",
        ),
        (
            "The price is 3.5 dollars.",
            "The price is three point five dollars.",
        ),
    ] {
        assert_eq!(narrar(texto, "en-us").unwrap(), [esperado], "{texto}");
    }
}

#[test]
fn blocos() {
    for l in include_str!("em_blocos.jsonl").lines() {
        let (t, max, n, esperado): (String, usize, usize, Vec<String>) =
            serde_json::from_str(l).unwrap();
        assert_eq!(em_blocos(&t, max, n), esperado, "{t}");
    }
    let t = (0..100)
        .map(|i| format!("Parágrafo {i}. {}", "palavra ".repeat(i % 7)))
        .collect::<Vec<_>>()
        .join("\n\n");
    let b = em_blocos(&t, 500, 12);
    assert!(b.len() <= 12 && b.iter().all(|p| p.chars().count() <= 500));
    assert_eq!(
        b.join(" ").split_whitespace().collect::<Vec<_>>(),
        t.split_whitespace().collect::<Vec<_>>()
    );
}
#[test]
fn entradas_longas() {
    for p in [
        "x", "!", "[", "1.111", "é ", "1-", "Sr. ", "***\n", "https://", "1° e ", "a\n", " ", "1",
        "123.", "[a](", "2 x ", "1/2 ", "5 km ", "😀 ", "1,", "3x4 ", "º", "- ",
    ] {
        let t = p.repeat(20_000 / p.chars().count());
        for (parte, _) in separar_trechos(&t) {
            assert!(parte.chars().count() <= 300);
            normalizar::limpar(&parte, "pt-br").unwrap();
        }
        em_blocos(&t, 20_000, 100);
    }
}
