//! Regras de leitura aplicadas em ordem antes do eSpeak NG.
use super::*;
use fancy_regex::Regex as Padrao;
type Grupos<'a> = fancy_regex::Captures<'a, str>;

// Compilar uma vez por regra. Sem ocorrência, mantém a String original.
macro_rules! trocar {
    ($s:ident, $padrao:expr, $valor:expr) => {{
        static REGRA: LazyLock<Padrao> = LazyLock::new(|| Padrao::new(&$padrao).unwrap());
        if let Cow::Owned(novo) = REGRA.try_replacen(&$s, 0, $valor)? {
            $s = novo;
        }
    }};
}

fn grupo<'a>(m: &Grupos<'a>, i: usize) -> &'a str {
    m.get(i).map_or("", |g| g.as_str())
}
fn inteiro(s: &str) -> &str {
    let v = s.trim_start_matches('0');
    if v.is_empty() { "0" } else { v }
}
fn numero(s: &str) -> f64 {
    s.replace(',', ".").parse().unwrap_or_default()
}
fn separar(s: &str) -> String {
    s.chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}
fn valor(n: &str, centavos: &str, nomes: [&str; 4], e: &str) -> String {
    let n = inteiro(n);
    let c = inteiro(centavos);
    let mut v = vec![];
    if n != "0" || c == "0" {
        v.push(format!("{n} {}", nomes[usize::from(n != "1")]));
    }
    if c != "0" {
        v.push(format!("{c} {}", nomes[2 + usize::from(c != "1")]));
    }
    v.join(e)
}
fn moeda(s: &str) -> (&'static str, &'static str) {
    match s.to_uppercase().as_str() {
        "R$" => ("real", "reais"),
        "€" => ("euro", "euros"),
        "£" => ("libra", "libras"),
        _ => ("dólar", "dólares"),
    }
}
fn dinheiro(m: &Grupos) -> String {
    let (um, varios) = moeda(&m[1]);
    let parte = m[2].replace('.', "");
    let n = inteiro(&parte);
    let dec = grupo(m, 3);
    if dec.len() > 2 {
        return format!("{n},{dec} {varios}");
    }
    let plural = if n.ends_with("000000") {
        format!("de {varios}")
    } else {
        varios.into()
    };
    valor(
        n,
        &format!("{dec:0<2}"),
        [um, &plural, "centavo", "centavos"],
        " e ",
    )
}
fn escala(m: &Grupos) -> String {
    let mut n = String::new();
    for (i, p) in m[2].split('.').enumerate() {
        if i > 0 && p.split(',').next().unwrap().len() != 3 {
            n.push(',');
        }
        n.push_str(p);
    }
    let unidade = m[3].to_lowercase();
    let mut escala = match unidade.as_str() {
        "k" => "mil",
        "mi" => "milhão",
        "bi" => "bilhão",
        "tri" => "trilhão",
        _ => &m[3],
    }
    .to_owned();
    if unidade.len() <= 3 && numero(n.split(',').next().unwrap()) > 1. {
        escala = escala.replace("ão", "ões");
    }
    let de = if escala.eq_ignore_ascii_case("mil") {
        ""
    } else {
        "de "
    };
    format!("{n} {escala} {de}{}", moeda(&m[1]).1)
}
fn ingles(m: &Grupos) -> String {
    let nomes = match &m[1] {
        "£" => ["pound", "pounds", "penny", "pence"],
        "€" => ["euro", "euros", "cent", "cents"],
        _ => ["dollar", "dollars", "cent", "cents"],
    };
    let n = m[2].replace(',', "");
    let d = grupo(m, 3);
    let escala = grupo(m, 4).to_lowercase() + &grupo(m, 5).to_lowercase();
    if !escala.is_empty() {
        let e = match escala.as_str() {
            "k" => "thousand",
            "m" | "mm" => "million",
            "b" | "bn" => "billion",
            "t" | "tn" => "trillion",
            s => s,
        };
        return format!("{n}{d} {e} {}", nomes[1]);
    }
    if !matches!(d.len(), 0 | 3) {
        return format!("{n}{d} {}", nomes[1]);
    }
    valor(&n, d.trim_start_matches('.'), nomes, " and ")
}
fn hora(s: &str) -> String {
    let n = if s.contains(',') { s } else { inteiro(s) };
    format!("{n} {}", if n == "1" { "hora" } else { "horas" })
}
fn lugar(antes: &str) -> bool {
    re!(r"(?i)\b(?:turma|bloco|sala|assento|poltrona|apartamento|apto|quadra|lote|casa|portão|ala|fila|série)\s+$").is_match(antes)
}
fn horas(m: &Grupos, t: &str) -> String {
    if m[0].ends_with('H') && lugar(&t[..m.get(0).unwrap().start()]) {
        return m[0].to_owned();
    }
    let mut h = hora(&m[1]);
    let min = inteiro(grupo(m, 2));
    let seg = inteiro(grupo(m, 3));
    if seg != "0" {
        h += &format!(", {min} min e {seg} s");
    } else if min != "0" {
        h += &format!(" e {min}");
    }
    h
}
fn graus(m: &Grupos, t: &str) -> String {
    let antes = &t[..m.get(0).unwrap().start()];
    if m[0].contains('º')
        && m[1].len() == 1
        && (lugar(antes) || re!(r"(?i)\b(?:[dn]?os?|aos?|alunos?)\s+$").is_match(antes))
    {
        return m[0].to_owned();
    }
    format!(
        "{} {}{} ",
        &m[1],
        if &m[1] == "1" { "grau" } else { "graus" },
        if grupo(m, 2) == "F" {
            " Fahrenheit"
        } else {
            ""
        }
    )
}
fn telefone(m: &Grupos) -> String {
    let (a, b) = (
        m[2].parse::<u32>().unwrap_or_default(),
        m[3].parse::<u32>().unwrap_or_default(),
    );
    if grupo(m, 1).is_empty()
        && a < b
        && ((a >= 1000 && b <= 2100) || (a.is_multiple_of(100) && b.is_multiple_of(100)))
    {
        return m[0].into();
    }
    format!("{}{}, {}", grupo(m, 1), separar(&m[2]), separar(&m[3]))
}
fn abreviada(m: &Grupos) -> String {
    let s = grupo(m, 1).to_lowercase() + &grupo(m, 2).to_lowercase();
    match s.as_str() {
        "sr" => "senhor",
        "srs" => "senhores",
        "sra" => "senhora",
        "sras" => "senhoras",
        "srta" => "senhorita",
        "dr" => "doutor",
        "drs" => "doutores",
        "dra" => "doutora",
        "dras" => "doutoras",
        "prof" => "professor",
        "profs" => "professores",
        "profa" => "professora",
        "eng" => "engenheiro",
        "exmo" => "excelentíssimo",
        "exma" => "excelentíssima",
        "sto" => "santo",
        "sta" => "santa",
        "jr" => "júnior",
        "av" => "avenida",
        "tel" => "telefone",
        "cia" => "companhia",
        "obs" => "observação",
        "art" => "artigo",
        "arts" => "artigos",
        "pág" | "p" => "página",
        "págs" | "pp" => "páginas",
        "fig" => "figura",
        "vol" => "volume",
        "cap" => "capítulo",
        "inc" => "inciso",
        "séc" => "século",
        "ap" | "apto" => "apartamento",
        _ => &m[0],
    }
    .to_owned()
}

const COMECO: &str = r"(?-i:O|A|Os|As|Ele|Ela|Eles|Elas|Eu|Como|Depois|Em|Que|Mas|E|No|Na|Quando|Se|Não|Foi|Já|Hoje|Então)\b";
const REIS: &str = "Pedro|João|Paulo|Luís|Henrique|Pio|Leão|Bento|Elizabeth|Isabel|Maria|Carlos|Filipe|Afonso|Napoleão|Jorge";
const DIVISOES: &str = "capítulos?|incisos?|títulos?|salmos?|livros?|volumes?|tomos?|partes?|atos?|cenas?|fases?|artigos?|anexos?";
const UMA: &str = "hora|pessoa|xícara|colher|vez|semana|unidade|gota|fatia|pitada|tonelada|libra|noite|lata|garrafa|dúzia";
const VARIAS: &str = "horas|pessoas|xícaras|colheres|vezes|semanas|unidades|gotas|fatias|pitadas|toneladas|libras|noites|latas|garrafas|dúzias|páginas|folhas|caixas|casas|palavras|letras|linhas|partes|parcelas|mulheres|crianças|meninas|famílias|empresas|cidades|escolas|lojas|mesas|cadeiras|camas|vagas|mortes|vítimas|músicas|fotos|mensagens|perguntas|respostas|questões|opções|aulas|provas|etapas|fases|calorias|vias|gemas|claras|maçãs|bananas|cebolas|batatas|cenouras";
const NUM: &str = r"\d+(?:,\d+)?";

fn romano(m: &Grupos, t: &str) -> String {
    static SOBRENOME: LazyLock<Padrao> = LazyLock::new(|| {
        Padrao::new(&format!(r"^\.\s+(?!{COMECO})(?:d[aeo]s?\s+)?[A-ZÀ-Ú]")).unwrap()
    });
    if m[2].len() == 1
        && re!(&format!("^({REIS})$")).is_match(&m[1])
        && SOBRENOME
            .is_match(&t[m.get(0).unwrap().end()..])
            .unwrap_or(false)
    {
        return m[0].to_owned();
    }
    let (mut n, mut maior) = (0, 0);
    for c in m[2].chars().rev() {
        let v = match c {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            _ => 100,
        };
        n += if v < maior { -v } else { v };
        maior = maior.max(v);
    }
    let sufixo = if n > 10 || re!(&format!("(?i)^({DIVISOES})")).is_match(&m[1]) {
        ""
    } else if matches!(&m[1], "Elizabeth" | "Isabel" | "Maria") {
        "ª"
    } else {
        "º"
    };
    format!("{} {n}{sufixo}", &m[1])
}
fn vezes(m: &Grupos) -> String {
    if &m[1] == "1" {
        "1 vez".to_string()
    } else {
        format!("{} vezes", &m[1])
    }
}
fn por(m: &Grupos, t: &str) -> String {
    let pos = m.get(0).unwrap();
    let a = &t[..pos.start()];
    let b = &t[pos.end()..];
    let a = &a[a.char_indices().rev().nth(39).map_or(0, |(i, _)| i)..];
    let b = &b[..b.char_indices().nth(30).map_or(b.len(), |(i, _)| i)];
    let conta = re!(r"(?i)(?:quanto (?:é|dá|são)|calcul[ea]r?|tabuada\W*)\s*$").is_match(a)
        || re!(r"^ (?:é|dá|são)\b").is_match(b);
    let coisa=re!(r"(?i)\b(?:escala|carros?|jipe|picape|caminhonete|tração|quadra|basquete|fotos?|formato|piso|azulejo|tela|mesa) $").is_match(a);
    let jogo = re!(
        r"(?i)\b(?:placar|jog\w+|partida|venc\w+|ganh\w+|perd\w+|empat\w+|gols?|golea\w+|derrot\w+|clássico)\b"
    );
    let times = re!(r"[A-ZÀ-Ú][\w-]+ $").is_match(a) && re!(r"^ [A-ZÀ-Ú]").is_match(b);
    let x = if conta {
        "vezes"
    } else if times || (!coisa && (jogo.is_match(a) || jogo.is_match(b))) {
        "a"
    } else {
        "por"
    };
    format!("{} {x} {}", &m[1], &m[2])
}
fn fracao(m: &Grupos, t: &str) -> String {
    let depois = &t[m.get(0).unwrap().end()..];
    let f = match &m[2] {
        "1/2" if re!(&format!(r"(?i)^\s*(?:{UMA}|{VARIAS})\b")).is_match(depois) => "meia",
        "1/2" => "meio",
        "1/3" => "um terço",
        "2/3" => "dois terços",
        "1/4" => "um quarto",
        _ => "três quartos",
    };
    if let Some(n) = m.get(1) {
        format!("{} e {f}", n.as_str())
    } else {
        f.into()
    }
}
fn unidade(s: &str) -> &str {
    match s.to_lowercase().as_str() {
        "km" => "quilômetro",
        "m" => "metro",
        "cm" => "centímetro",
        "mm" => "milímetro",
        "kg" => "quilo",
        "g" => "grama",
        "mg" => "miligrama",
        "l" => "litro",
        "ml" => "mililitro",
        "dl" => "decilitro",
        "min" => "minuto",
        "s" => "segundo",
        "h" => "hora",
        _ => s,
    }
}
fn medida(m: &Grupos) -> String {
    let mil = grupo(m, 2);
    let plural = if mil.is_empty() && numero(&m[1]) < 2. {
        ""
    } else {
        "s"
    };
    let mut v = format!("{}{mil} {}{plural}", &m[1], unidade(&m[3]));
    if let Some(p) = m.get(4) {
        v += if matches!(p.as_str(), "²" | "2") {
            " quadrado"
        } else {
            " cúbico"
        };
        v += plural;
    }
    if let Some(u) = m.get(5) {
        v += " por ";
        v += unidade(u.as_str());
    }
    v
}
fn feminino(m: &Grupos) -> String {
    let Ok(n) = m[0].parse::<usize>() else {
        return m[0].into();
    };
    let (c, d, u) = (n / 100, n % 100 / 10, n % 10);
    let especial = matches!(u, 1 | 2) && d != 1;
    if c < 2 && !especial {
        return m[0].into();
    }
    let centena = [
        "",
        "cento",
        "duzentas",
        "trezentas",
        "quatrocentas",
        "quinhentas",
        "seiscentas",
        "setecentas",
        "oitocentas",
        "novecentas",
    ][c];
    let dezena = [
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
    ][d];
    let resto = (n % 100).to_string();
    let partes = if especial {
        [centena, dezena, if u == 1 { "uma" } else { "duas" }]
    } else {
        [centena, if n.is_multiple_of(100) { "" } else { &resto }, ""]
    };
    partes
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" e ")
}

fn portugues(mut s: String) -> Result<String> {
    const ABREV: &str = "sr|srs|sra|sras|srta|dr|drs|dra|dras|prof|profs|profa|eng|exmo|exma|sto|sta|jr|av|tel|cia|obs";
    const MOEDA: &str = r"(?i)(?<![\w$])(R\$|US\$|U\$|\$|€|£)\s*";
    const ESCRITA: &str = r"(?:\s+(?:de\s+)?(?:reais|real|dólares|dólar|euros?|libras?)\b)?";
    const H: &str = r"([01]?\d|2[0-4])";
    trocar!(s, r"(?i)\bn\.?\s?[º°](s?)\.?\s*", "número${1} ");
    trocar!(s, r"(?<=\d)\.(?=[ºª°])", "");
    trocar!(
        s,
        r"(?i)\b(\d{1,3})[°º](?=\s*(?:vias?|parcelas?|séries?|fases?|turmas?|edição|vez|partes?|filhas?|cláusulas?|colocadas?|rodadas?|etapas?|temporadas?|aulas?|varas?|divisão|semanas?)\b)",
        "${1}ª"
    );
    trocar!(
        s,
        r"(?i)\b(\d{1,3})°(?=(?:\s+e\s+\d+°)?\s*(?:lugar(?:es)?|colocados?|andar(?:es)?|turnos?|anos?|dias?|semestres?|bimestres?|trimestres?|grau|tempos?|passos?|capítulos?|episódios?|ciclos?|períodos?|filhos?|lotes?|pisos?|parágrafos?|de (?:janeiro|fevereiro|março|abril|maio|junho|julho|agosto|setembro|outubro|novembro|dezembro))\b)",
        "${1}º"
    );
    trocar!(
        s,
        r"(?i)(\b(?:[nd]?o|dia|artigos?|parágrafos?)\s+|\barts?\.?\s*|§\s*|\bem\s+(?=[12]°))(\d+)°(?!\s*[CF]\b)",
        "${1}${2}º"
    );
    trocar!(s, r"(?<=\d\d)º(?=\s[CF]\b)|(?<=,\d)º|(?<=\ba \d\d\d)º", "°");
    trocar!(s, r"§§\s*", "parágrafos ");
    trocar!(s, r"§\s*", "parágrafo ");
    trocar!(s, r"(?i)\b(dr|sr|prof)\.?ª\.?", "${1}a.");
    trocar!(s, r"(?<!& )\bCIA\b|\bSR\b(?!\.)", |m: &Grupos| separar(
        &m[0]
    ));
    trocar!(s, r"(?i)\bjr\.(?=\s+(?-i:[A-ZÀ-Ú]))", "júnior.");
    trocar!(
        s,
        format!(r#"(?i)\b({ABREV})\.(?!["'”’)\]\s]*$|\.|\s+{COMECO})"#),
        abreviada
    );
    trocar!(
        s,
        format!(r"(?i)\b({ABREV})(?=\.)|(?-i:\b([Ss]rs?|[Ss]ras?|[Ss]rta|[Dd]ra?)\b)"),
        abreviada
    );
    trocar!(
        s,
        r"(?i)\b(art|arts|pág|págs|p|pp|fig|vol|cap|inc|séc|ap|apto)\.(?=\s*(?:\d|(?-i:[IVXL]+)\b))",
        abreviada
    );
    trocar!(s, r"(?i)\bltda\b", "limitada");
    trocar!(s, r"\bPe\.(?=\s+[A-ZÀ-Ú])", "padre");
    trocar!(
        s,
        r"\bD\.(?=\s+(?:Pedro|João|Manuel|Afonso|Sebastião|Henrique|Dinis|José|Miguel|Luís|Quixote|Casmurro)\b)",
        "dom"
    );
    trocar!(
        s,
        r"\bD\.(?=\s+(?:Maria|Ana|Teresa|Isabel|Leopoldina|Helena|Rosa|Lúcia)\b)",
        "dona"
    );
    trocar!(
        s,
        r"(?<![A-Z]\.\s)\bR\.(?=\s+(?:d[aeo]s?\s+)?[A-ZÀ-Ú][^.,]{2,40},\s*(?:número|\d)(?!\d* anos))",
        "rua"
    );
    trocar!(
        s,
        r"(?i)(?<!\S)([pcs])/(?=\s?[^\W\d]{2})\s?",
        |m: &Grupos| match m[1].to_lowercase().as_str() {
            "p" => "para ",
            "c" => "com ",
            _ => "sem ",
        }
    );
    trocar!(s, r"(?i)(?<!\S)s/n\b", "sem número");
    trocar!(
        s,
        r"(?<=\d)\s?p\.\s?p(?:\.(?!\s*$))?",
        " pontos percentuais"
    );
    trocar!(
        s,
        format!(
            r"\b((?i:{DIVISOES}|séculos?)|{REIS}) (?=[IVX]|XL|LX)((?:XC|XL|L?X{{0,3}})(?:IX|IV|V?I{{0,3}}))(?<=[IVXL])\b"
        ),
        |m: &Grupos| romano(m, &s)
    );
    trocar!(s, r"\b(I{1,2})(?= Guerra)", |m: &Grupos| format!(
        "{}ª",
        m[1].len()
    ));

    // Documentos, telefones, moeda e frações.
    trocar!(
        s,
        r"\b(?:\d{3}\.\d{3}\.\d{3}-\d\d|\d\d\.\d{3}\.\d{3}(?:/\d{4}-\d\d|-\d)|\d\d\.?\d{3}-\d{3})\b(?!-)",
        |m: &Grupos| m[0]
            .split(['.', '/', '-'])
            .map(separar)
            .collect::<Vec<_>>()
            .join(", ")
    );
    trocar!(
        s,
        r"(\(\d\d\)\s*)?(?<![\d-])(\d{4,5})-(\d{4})(?![\d-])",
        telefone
    );
    trocar!(
        s,
        r"(?i)(?<![\w.,])(\d{1,3})\s?x\s+(?:de\s+)?(?=(?:R|US?)\$)",
        |m: &Grupos| vezes(m) + " de "
    );
    trocar!(
        s,
        format!(
            r"{MOEDA}(\d+(?:\.\d{{3}})*(?:[.,]\d+)?)\s*(mil|k|(?:mi|bi|tri)(?:lh(?:ão|ões))?)\b{ESCRITA}"
        ),
        escala
    );
    trocar!(
        s,
        format!(r"{MOEDA}(\d+(?:\.\d{{3}}(?!\d))*)(?:[.,](\d+))?{ESCRITA}"),
        dinheiro
    );
    trocar!(s, r"(?<=reais|tavos)\s?/\s?(\w+)", |m: &Grupos| format!(
        " por {}",
        unidade(&m[1])
    ));
    trocar!(
        s,
        r"(?<![\d.,])[1-9]\d{0,2}(?:\.\d{3})+(?!\d|\.\d)",
        |m: &Grupos| m[0].replace('.', "")
    );
    trocar!(
        s,
        format!(
            r"(?i)(?<!\bdia )(?<!\bem )(?<![\d/.,])(?:(\d+) )?(1/[234]|[23]/[34])(?![\d/])(?<!2/4)(?<!3/3)(?=\s+(?:de|d[ao]s?|del[ae]s?|copos?|litros?|quilos?|{UMA}|{VARIAS})\b)(?!\s+(?:de (?:manhã|tarde|noite)|d(?:e|[ao]s?)\s+\d+\s?(?:h|:\d)))"
        ),
        |m: &Grupos| fracao(m, &s)
    );
    trocar!(s, r"(?i)(?<=\d)(\s?(?:cm|mm|m))\s?x\s?(?=\d)", "${1} por ");
    trocar!(
        s,
        format!(r"(?i)(?<=\d)\s?x\s?(?={NUM}(?:\s?x\s?{NUM})?\s?(?:cm|mm|m)\b)"),
        " por "
    );
    trocar!(s, format!(r"(?i)(?<=\d)\s?x\s?(?={NUM}\s*=)"), " vezes ");
    trocar!(
        s,
        r"(?i)(?<![\w.,])(\d{1,2})\s?x\s?(\d{1,2})(?!\w|[.,]\d)",
        |m: &Grupos| por(m, &s)
    );
    trocar!(s, r"(?i)(?:(?<=\bem )|(?<=\baté ))(\d{1,3})x\b", vezes);
    trocar!(
        s,
        r"(?i)(?<![\w.,])(\d{1,3})x(?=\s+(?:de|sem|no|na|com|mais|por|ao|maior|menor|\d)\b)",
        vezes
    );

    // Horários, porcentagens, graus, intervalos e medidas.
    trocar!(
        s,
        format!(r"(?i)(?<![\d.,:]){H}:([0-5]\d)\s?h(?:r?s)?\b"),
        |m: &Grupos| horas(m, &s)
    );
    trocar!(s, r"(?<![\d.,:])(\d{1,2}):00(?=\s*min)", |m: &Grupos| {
        inteiro(&m[1]).to_owned()
    });
    trocar!(
        s,
        format!(
            r"(?i)(\b(?:às|as|à|das?|até|pelas?|entre)\s+){H}:00(?![\d:])(?:(\s+e\s+){H}:00(?![\d:]))?"
        ),
        |m: &Grupos| {
            let mut h = m[1].to_owned() + &hora(&m[2]);
            if let Some(v) = m.get(4) {
                h += " e ";
                h += &hora(v.as_str());
            }
            h
        }
    );
    trocar!(
        s,
        format!(r"(?i)(?<![\d.,:]){H}:(00)(?=\s+às\s+\d)"),
        |m: &Grupos| horas(m, &s)
    );
    trocar!(
        s,
        format!(r"(?<![\d.,:])(?!0){H}:(00)(?=[-–]\d\d?:[0-5]\d(?![\d:]))"),
        |m: &Grupos| horas(m, &s)
    );
    trocar!(
        s,
        format!(r"(horas\s?[-–—]\s?){H}:00(?![\d:])"),
        |m: &Grupos| format!("{}{} horas", &m[1], inteiro(&m[2]))
    );
    trocar!(
        s,
        format!(
            r"(?<![\d.,:])({NUM})(?:\s?h(?:r?s)?|H(?:R?S)?)(?:([0-5]\d)(?:m|min)?(?:([0-5]\d)s)?)?\b"
        ),
        |m: &Grupos| horas(m, &s)
    );
    trocar!(s, r"(?<=\d)\s*%", " por cento");
    trocar!(
        s,
        r"(?<=por cento )a\.([am])(?:\.(?!\s*$))?",
        |m: &Grupos| if &m[1] == "a" { "ao ano" } else { "ao mês" }
    );
    trocar!(
        s,
        format!(r"(?<!\d)({NUM})\s?(?:°\s?[CF]?|º[CF])\s?[-–]\s?(?={NUM}\s?[°º])"),
        "${1} a "
    );
    trocar!(
        s,
        format!(r"(?<!\d)({NUM})\s*(?:°|º(?=[CF]\b))(?:\s*(?:graus?|([CF]))\b)?"),
        |m: &Grupos| graus(m, &s)
    );
    trocar!(s, r"(horas?(?: e \d+)?)[-–](?=\d)", "${1} às ");
    trocar!(s, r"(?<=reais|cento|tavos)\s?[-–]\s?(?=\d)", " a ");
    trocar!(s, r"\b\d+(?:-\d+){2,}\b(?!\s*=)", |m: &Grupos| m[0]
        .replace('-', ", "));
    trocar!(
        s,
        format!(r"(?<!\d)({NUM})(\s?(?:km|kg|cm|mm|m[lL]|mg|g|m|min))[-–](?={NUM}\2\b)"),
        "${1} a "
    );
    trocar!(
        s,
        format!(r"(?<![\w.,-])({NUM})[-–]({NUM})(?![\d-]|\s*=)"),
        |m: &Grupos| format!(
            "{}{}{}",
            &m[1],
            if numero(&m[1]) < numero(&m[2]) {
                " a "
            } else {
                ", "
            },
            &m[2]
        )
    );
    trocar!(s, r"(?<![\w.,])(\d)m(\d\d)\b", |m: &Grupos| format!(
        "{} metro{} e {}",
        &m[1],
        if &m[1] > "1" { "s" } else { "" },
        &m[2]
    ));
    trocar!(
        s,
        format!(
            r"(?<!\banos )(?<![\w.,:/])(?![345]g\b(?! de\b))({NUM})( mil)?\s?([kKcm]?m|KM|[kKm]?g|K[Gg]|m?[lL]|min|s)([²³]|(?<=m)[23]\b)?(?:/(\w+))?(?![\w/²³])"
        ),
        medida
    );
    trocar!(
        s,
        format!(r"(?i)(?<![\w.,:/-])1(?=(?: em 1| e meia)? (?:{UMA})\b)"),
        "uma"
    );
    trocar!(
        s,
        format!(
            r"(?i)(?<!\bdia )(?<![\w.,:/-])\d{{1,3}}(?=(?: (?:a|e|ou|em) \d+| e meia)?(?: mil)? (?:{VARIAS})\b)"
        ),
        feminino
    );
    trocar!(
        s,
        r"(?i)(?:(?<=\b[àad]s )|(?<=\b[dn]as )|(?<=\bpelas ))\d{1,3}\b(?!\s?%|/|[.,]\d)",
        feminino
    );
    trocar!(s, r"(?i)(?<=\bà )1\b(?!\s?%|/|[.,]\d)", "uma");
    trocar!(
        s,
        r"\b(?:ABNT|AM|BNDES|CDI|CM|CPI|CV|DC|DNA|FMI|GPU|HBO|HDMI|IBGE|ICMS|IGPM|IMC|IML|INSS|IPCA|IPTU|IPVA|IRPF|LCA|LCI|MC|MD|MDC|ML|MMA|RNA|TDAH|UFC|UFMG|UFRJ|UFSC|URL|XL|XXL)\b",
        |m: &Grupos| separar(&m[0]).replace('E', "É")
    );
    trocar!(s, r"\bMEC\b", "méqui");
    trocar!(
        s,
        r"\b(?:AIDS|DI|LED|LI|MI|MIX|PIS|PIX|PUC|SAC|SUS|VIP)\b",
        |m: &Grupos| m[0].to_lowercase()
    );
    trocar!(s, r"\baids\b", "aidis");
    trocar!(
        s,
        r"(?i)(^|[^\w\s]\s*)([éêô])(?=\s*(?:[^\w\s]|$))",
        "${1}${2}h"
    );
    Ok(s)
}

pub(super) fn limpar(t: &str, idioma: &str) -> Result<String> {
    let t: String = t.nfc().collect();
    let t = re!(r"\s+").replace_all(&t, " ");
    let t = re!("[ﬀ-ﬆ]").replace_all(&t, |m: &regex::Captures| m[0].nfkc().collect::<String>());
    let mut s = sem_links(&t).into_owned();
    trocar!(s, r"^\s*(?:[-*•]|#+)\s+", "");
    let vezes = match idioma {
        "es" => " por ",
        "it" => " per ",
        "hi" => " गुणा ",
        _ => " × ",
    };
    trocar!(s, r"(?<=\d)(\s?)\*{1,2}\1(?=\d)", vezes);
    trocar!(s, r"(?<=[^\W_])_+(?=[^\W_])", " ");
    trocar!(s, r"[*_`]+|(?<!\w)#+(?!\d)|#{2,}", "");
    if idioma == "pt-br" || idioma.starts_with("en-") {
        trocar!(
            s,
            r"(?<!\w)#(?=\d)",
            if idioma == "pt-br" {
                "número "
            } else {
                "number "
            }
        );
    }
    if let Cow::Owned(novo) = SIMBOLOS.replace_all(&s, " ") {
        s = novo;
    }
    let menos = match idioma {
        "pt-br" | "es" => " menos ",
        "fr-fr" => " moins ",
        "it" => " meno ",
        "hi" => " माइनस ",
        _ => " minus ",
    };
    trocar!(s, format!(r"(?<=[\dxy])\s?[-–−]\s?(?={NUM}\s?=)"), menos);
    if idioma == "pt-br" {
        trocar!(
            s,
            format!(
                r"(?i)(\b(?:quanto (?:é|dá|são)|calcul[ea]r?|resolva)\s+{NUM})\s?[-–−]\s?(?=\d)|(?<=\d)\s?[-–−]\s?(?={NUM}\s+(?:dá|é igual)\b)"
            ),
            "${1} menos "
        );
    }
    trocar!(s, r"(?<=\S)\s+[–-]+\s+(?=\S)", " — ");
    trocar!(s, r"[।॥]", ".");
    if idioma == "pt-br" {
        s = portugues(s)?;
    } else if idioma.starts_with("en-") {
        trocar!(
            s,
            r"(?i)(?<![\w$])(?:US)?([$£€])\s*(\d+(?:,\d{3})*)(\.\d+)?(?:[\s-]*(thousand|million|billion|trillion)\b|(k|mm?|bn?|tn?)\b)?(?!\w)",
            ingles
        );
    }
    trocar!(s, r"(?<!\s)\s+(?=[.,…](?:\s|$))", "");
    Ok(s.split_whitespace().collect::<Vec<_>>().join(" "))
}
