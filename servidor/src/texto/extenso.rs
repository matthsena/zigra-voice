//! Escreve os números por extenso, para o modelo que lê letras em vez de fonemas.
use super::*;

const UNIDADES: [&str; 20] = [
    "zero",
    "um",
    "dois",
    "três",
    "quatro",
    "cinco",
    "seis",
    "sete",
    "oito",
    "nove",
    "dez",
    "onze",
    "doze",
    "treze",
    "quatorze",
    "quinze",
    "dezesseis",
    "dezessete",
    "dezoito",
    "dezenove",
];
const DEZENAS: [&str; 10] = [
    "",
    "",
    "vinte",
    "trinta",
    "quarenta",
    "cinquenta",
    "sessenta",
    "setenta",
    "oitenta",
    "noventa",
];
const CENTENAS: [&str; 10] = [
    "",
    "cento",
    "duzentos",
    "trezentos",
    "quatrocentos",
    "quinhentos",
    "seiscentos",
    "setecentos",
    "oitocentos",
    "novecentos",
];
const ESCALAS: [[&str; 2]; 5] = [
    ["", ""],
    ["mil", "mil"],
    ["milhão", "milhões"],
    ["bilhão", "bilhões"],
    ["trilhão", "trilhões"],
];
const ORDINAIS: [[&str; 10]; 3] = [
    [
        "", "primeiro", "segundo", "terceiro", "quarto", "quinto", "sexto", "sétimo", "oitavo",
        "nono",
    ],
    [
        "",
        "décimo",
        "vigésimo",
        "trigésimo",
        "quadragésimo",
        "quinquagésimo",
        "sexagésimo",
        "septuagésimo",
        "octogésimo",
        "nonagésimo",
    ],
    [
        "",
        "centésimo",
        "ducentésimo",
        "trecentésimo",
        "quadringentésimo",
        "quingentésimo",
        "sexcentésimo",
        "septingentésimo",
        "octingentésimo",
        "nongentésimo",
    ],
];
const MESES: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
const EN_UNIDADES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const EN_DEZENAS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const EN_ESCALAS: [&str; 5] = ["", "thousand", "million", "billion", "trillion"];

fn ate_mil(n: usize) -> String {
    if n == 100 {
        return "cem".into();
    }
    let mut partes = vec![];
    if n >= 100 {
        partes.push(CENTENAS[n / 100]);
    }
    let resto = n % 100;
    if resto >= 20 {
        partes.push(DEZENAS[resto / 10]);
        if !resto.is_multiple_of(10) {
            partes.push(UNIDADES[resto % 10]);
        }
    } else if resto > 0 {
        partes.push(UNIDADES[resto]);
    }
    partes.join(" e ")
}

fn cardinal(digitos: &str) -> String {
    // Códigos com zero à esquerda e números enormes são lidos dígito a dígito.
    if digitos.len() > 15 || (digitos.len() > 1 && digitos.starts_with('0')) {
        let nomes: Vec<_> = digitos
            .bytes()
            .map(|b| UNIDADES[usize::from(b - b'0')])
            .collect();
        return nomes.join(" ");
    }
    let mut n: usize = digitos.parse().unwrap_or_default();
    if n == 0 {
        return UNIDADES[0].into();
    }
    let mut grupos = vec![];
    for escala in ESCALAS {
        if !n.is_multiple_of(1000) {
            grupos.push((n % 1000, escala));
        }
        n /= 1000;
    }
    let mut saida = String::new();
    for (i, &(valor, escala)) in grupos.iter().enumerate().rev() {
        if !saida.is_empty() {
            let liga = i == 0 && (valor < 100 || valor.is_multiple_of(100));
            saida.push_str(if liga { " e " } else { " " });
        }
        if escala[0] != "mil" || valor > 1 {
            saida.push_str(&ate_mil(valor));
            saida.push(' ');
        }
        saida.push_str(escala[usize::from(valor > 1)]);
        saida.truncate(saida.trim_end().len());
    }
    saida
}

fn en_ate_mil(n: usize) -> String {
    let mut partes = vec![];
    if n >= 100 {
        partes.push(format!("{} hundred", EN_UNIDADES[n / 100]));
    }
    let resto = n % 100;
    if resto >= 20 {
        let dez = EN_DEZENAS[resto / 10];
        if resto.is_multiple_of(10) {
            partes.push(dez.into());
        } else {
            partes.push(format!("{dez}-{}", EN_UNIDADES[resto % 10]));
        }
    } else if resto > 0 {
        partes.push(EN_UNIDADES[resto].into());
    }
    partes.join(" ")
}

fn en_cardinal(digitos: &str) -> String {
    if digitos.is_empty() {
        return EN_UNIDADES[0].into();
    }
    if digitos.len() > 15 || (digitos.len() > 1 && digitos.starts_with('0')) {
        return digitos
            .bytes()
            .map(|b| EN_UNIDADES[usize::from(b - b'0')])
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut n: u64 = digitos.parse().unwrap_or_default();
    if n == 0 {
        return EN_UNIDADES[0].into();
    }
    let mut grupos = vec![];
    let mut escala = 0;
    while n > 0 {
        let parte = n % 1000;
        if parte > 0 {
            grupos.push((parte, EN_ESCALAS[escala.min(EN_ESCALAS.len() - 1)]));
        }
        n /= 1000;
        escala += 1;
    }
    grupos
        .iter()
        .rev()
        .map(|(valor, escala)| {
            let texto = en_ate_mil(*valor as usize);
            if escala.is_empty() {
                texto
            } else {
                format!("{texto} {escala}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Escreve números, horas e porcentagens por extenso em inglês.
pub(super) fn ingles(t: &str) -> String {
    let t = re!(r"\b(\d{1,2}):(\d{2})\b").replace_all(t, |m: &regex::Captures| {
        let (hora, minuto): (usize, usize) = match (m[1].parse(), m[2].parse()) {
            (Ok(h), Ok(m)) if h < 24 && m < 60 => (h, m),
            _ => return m[0].to_owned(),
        };
        let h = en_cardinal(&hora.to_string());
        if minuto == 0 {
            format!("{h} o'clock")
        } else if minuto < 10 {
            format!("{h} oh {}", EN_UNIDADES[minuto])
        } else {
            format!("{h} {}", en_cardinal(&minuto.to_string()))
        }
    });
    let t = re!(r"\b(\d+(?:,\d{3})*(?:\.\d+)?)\s*%").replace_all(&t, |m: &regex::Captures| {
        let texto: &str = &m[1];
        let (inteiro, fracao) = match texto.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (texto, None),
        };
        let mut saida = en_cardinal(&inteiro.replace(',', ""));
        if let Some(fracao) = fracao {
            let digitos = fracao
                .bytes()
                .map(|b| EN_UNIDADES[usize::from(b - b'0')])
                .collect::<Vec<_>>()
                .join(" ");
            saida.push_str(" point ");
            saida.push_str(&digitos);
        }
        saida.push_str(" percent");
        saida
    });
    re!(r"\b\d+(?:,\d{3})*(?:\.\d+)?\b")
        .replace_all(&t, |m: &regex::Captures| {
            let (inteiro, fracao) = match m[0].split_once('.') {
                Some((a, b)) => (a, Some(b)),
                None => (m[0].as_ref(), None),
            };
            let inteiro = inteiro.replace(',', "");
            let mut saida = en_cardinal(&inteiro);
            if let Some(fracao) = fracao {
                let digitos = fracao
                    .bytes()
                    .map(|b| EN_UNIDADES[usize::from(b - b'0')])
                    .collect::<Vec<_>>()
                    .join(" ");
                saida.push_str(" point ");
                saida.push_str(&digitos);
            }
            saida
        })
        .into_owned()
}

fn ordinal(digitos: &str, feminino: bool) -> String {
    let n: usize = digitos.parse().unwrap_or(1000);
    if !(1..1000).contains(&n) {
        return cardinal(digitos);
    }
    let partes: Vec<_> = [n / 100, n / 10 % 10, n % 10]
        .into_iter()
        .zip(ORDINAIS.iter().rev())
        .map(|(i, nomes)| nomes[i])
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_suffix('o') {
            Some(raiz) if feminino => format!("{raiz}a"),
            _ => p.into(),
        })
        .collect();
    partes.join(" ")
}

/// "um" e "dois" concordam com a palavra seguinte.
fn concordar(numero: String, proxima: &str) -> String {
    let feminina = re!(r"(?i)^(?:\p{L}+(?:a|as|ã|ãs|ção|ções|dade|dades|agem|agens)|vez|vezes|mulher(?:es)?)$")
        .is_match(proxima)
        && !re!(r"(?i)^(?:dias?|(?:quilo|mili|centi|pro|dia)?gramas?|\p{L}*(?:emas?|omas?|istas?)|mapas?|planetas?|gorilas?|clima|para|a|as|da|das|na|nas|uma|cada|essa|esta|mas)$")
            .is_match(proxima);
    if feminina {
        for (de, para) in [("um", "uma"), ("dois", "duas")] {
            if let Some(inicio) = numero.strip_suffix(de)
                && (inicio.is_empty() || inicio.ends_with(' '))
            {
                return format!("{inicio}{para}");
            }
        }
    }
    numero
}

pub(super) fn escrever(t: &str) -> String {
    use regex::Captures;
    let t = re!(r"(\d+)([ºª])").replace_all(t, |m: &Captures| ordinal(&m[1], &m[2] == "ª"));
    let t = re!(r"\b(\d{1,2})/(\d{1,2})(?:/(\d{4}|\d{2}))?\b").replace_all(&t, |m: &Captures| {
        let (dia, mes): (usize, usize) = (
            m[1].parse().unwrap_or_default(),
            m[2].parse().unwrap_or_default(),
        );
        if !(1..=31).contains(&dia) || !(1..=12).contains(&mes) {
            return m[0].to_owned();
        }
        let dia = if dia == 1 {
            "primeiro".into()
        } else {
            cardinal(&dia.to_string())
        };
        let ano = m
            .get(3)
            .map(|a| format!(" de {}", cardinal(a.as_str())))
            .unwrap_or_default();
        format!("{dia} de {}{ano}", MESES[mes - 1])
    });
    let t = re!(r"(\d+),(0*)(\d*)").replace_all(&t, |m: &Captures| {
        let mut partes = vec![cardinal(&m[1]), "vírgula".into()];
        partes.extend(m[2].chars().map(|_| UNIDADES[0].to_owned()));
        if !m[3].is_empty() {
            partes.push(cardinal(&m[3]));
        }
        if m[2].is_empty() && m[3].is_empty() {
            return m[0].to_owned();
        }
        partes.join(" ")
    });
    // Entre dois números, cada sinal tem uma leitura.
    let mut t = t.into_owned();
    for (sinal, leitura) in [
        ('.', " ponto "),
        ('/', " barra "),
        (':', " e "),
        ('×', " vezes "),
        ('+', " mais "),
        ('=', " é igual a "),
    ] {
        if t.contains(sinal) {
            let regra = Regex::new(&format!(
                r"(\d)\s*{}\s*(\d)",
                regex::escape(&sinal.to_string())
            ));
            // Duas passadas: em 1.2.3, os pares dividem o número do meio.
            for _ in 0..2 {
                if let Ok(r) = &regra {
                    t = r
                        .replace_all(&t, format!("${{1}}{leitura}${{2}}"))
                        .into_owned();
                }
            }
        }
    }
    let t = re!(r"(\p{L})(\d)").replace_all(&t, "$1 $2");
    let t = re!(r"(\d+)(\s*)(\p{L}*)").replace_all(&t, |m: &Captures| {
        let numero = concordar(cardinal(&m[1]), if m[2].is_empty() { "" } else { &m[3] });
        let espaco = if m[3].is_empty() { &m[2] } else { " " };
        format!("{numero}{espaco}{}", &m[3])
    });
    let t = re!(r"\s*&\s*").replace_all(&t, " e ");
    let t = re!(r"\s*=\s*").replace_all(&t, " é igual a ");
    let t = re!(r"\s*@\s*").replace_all(&t, " arroba ");
    let t = re!(r"(?i)\bwww\b").replace_all(&t, "dáblio dáblio dáblio");
    // Endereços como exemplo.com.br; a minúscula evita juntar duas frases.
    let mut t = t.into_owned();
    for _ in 0..2 {
        let regra = re!(r"(\p{L}{2}|\p{L}\d|\d)\.(\p{Ll}{2,})");
        t = regra.replace_all(&t, "$1 ponto $2").into_owned();
    }
    espacos(&t.replace("e/ou", "e ou").replace('/', " barra "))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros_por_extenso() {
        for (texto, esperado) in [
            ("0, 7, 16 e 21", "zero, sete, dezesseis e vinte e um"),
            ("100 e 101", "cem e cento e um"),
            ("1000 e 1100", "mil e mil e cem"),
            ("1234 reais", "mil duzentos e trinta e quatro reais"),
            ("em 2026", "em dois mil e vinte e seis"),
            ("1000000 de reais", "um milhão de reais"),
            ("2500000", "dois milhões e quinhentos mil"),
            ("1001000", "um milhão e mil"),
            ("3º andar, 21ª via", "terceiro andar, vigésima primeira via"),
            ("1,80 metro", "um vírgula oitenta metro"),
            ("2,05 e 0,5", "dois vírgula zero cinco e zero vírgula cinco"),
            (
                "no dia 25/12/2026",
                "no dia vinte e cinco de dezembro de dois mil e vinte e seis",
            ),
            ("dia 1/2", "dia primeiro de fevereiro"),
            (
                "192.168.0.100",
                "cento e noventa e dois ponto cento e sessenta e oito ponto zero ponto cem",
            ),
            ("João 3:16", "João três e dezesseis"),
            ("H1N1 e 5G", "H um N um e cinco G"),
            ("007", "zero zero sete"),
            ("1 criança, 2 maçãs", "uma criança, duas maçãs"),
            (
                "2 dias, 1 problema e 22 gramas",
                "dois dias, um problema e vinte e dois gramas",
            ),
            ("5 menos 3 = 2", "cinco menos três é igual a dois"),
            (
                "ana@exemplo.com.br",
                "ana arroba exemplo ponto com ponto br",
            ),
            (
                "www.zigra.com.br/voz",
                "dáblio dáblio dáblio ponto zigra ponto com ponto br barra voz",
            ),
            ("É o fim.Será? Sim e/ou não.", "É o fim.Será? Sim e ou não."),
            ("Olá, mundo!", "Olá, mundo!"),
        ] {
            assert_eq!(escrever(texto), esperado, "{texto}");
        }
    }
}
