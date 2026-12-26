"""Do texto escrito aos trechos que a Kokoro fala."""

import re
import threading
import unicodedata
from bisect import bisect_left
from dataclasses import dataclass
from itertools import pairwise

# Trechos curtos demais saem artificiais; longos demais, apressados. O primeiro é menor
# para a fala começar logo. Só passa do ideal uma frase comprida, e ela é cortada no maior: o som
# de um trecho só sai quando ele fica pronto.
PRIMEIRO, IDEAL, MAIOR = 40, 200, 300
NO_MEIO_DA_FRASE, ENTRE_FRASES, ENTRE_PARAGRAFOS, MAXIMO_DE_PAUSA = 0.1, 0.25, 0.6, 10.0

PAUSA = re.compile(
    r"(?:\[pausa\s+|<break\s+time=[\"'])(\d+(?:[.,]\d+)?)\s*(ms|s|seg|segundos?)?(?:\]|[\"']\s*/?>)", re.I
)
FIM_DE_FRASE = r"(?<![.!?…।])[.!?…।]+[\"'”’)\]]*"

# Ditas por inteiro; o ponto delas não termina a frase.
ABREVIADAS = {
    "sr": "senhor", "srs": "senhores", "sra": "senhora", "sras": "senhoras", "srta": "senhorita",
    "dr": "doutor", "drs": "doutores", "dra": "doutora", "dras": "doutoras", "prof": "professor",
    "profs": "professores", "profa": "professora", "eng": "engenheiro", "exmo": "excelentíssimo",
    "exma": "excelentíssima", "sto": "santo", "sta": "santa", "jr": "júnior", "av": "avenida",
    "tel": "telefone", "cia": "companhia", "obs": "observação",
}  # fmt: skip
ANTES_DE_NUMERO = {
    "art": "artigo", "arts": "artigos", "pág": "página", "págs": "páginas", "p": "página", "pp": "páginas",
    "fig": "figura", "vol": "volume", "cap": "capítulo", "inc": "inciso", "séc": "século", "ap": "apartamento", "apto": "apartamento",
}  # fmt: skip
# Só para não parar a voz no meio da frase, nos outros idiomas também.
OUTRAS_ABREVIADAS = "etc|ex|n|nº|pe|ltda|mr|mrs|ms|st|vs|gen|cf|sig|dott|avv|mm|mme|avda|uds?|डॉ|प्रो"
ABREVIACOES = re.compile(
    rf"\b(?:{'|'.join((*ABREVIADAS, *ANTES_DE_NUMERO))}|{OUTRAS_ABREVIADAS}|[a-z]\.[a-z]|(?-i:[A-Z]))\.$", re.I
)


@dataclass
class Trecho:
    texto: str
    pausa: float  # segundos de silêncio depois dele


def juntar_linhas(texto: str) -> str:
    """Desfaz a quebra em largura fixa (PDF, e-mail, .txt antigo). Listas, versos, diálogos e títulos ficam."""
    texto = unicodedata.normalize("NFC", texto)  # do PDF e do Mac, o acento vem separado da letra
    linhas = "\n".join(linha.rstrip() for linha in texto.splitlines())
    return re.sub(r"(?m)^.+(?:\n.+)+", _refazer_paragrafo, linhas)


# Quem termina a linha numa destas não terminou a frase.
LIGACOES = re.compile(
    r"\b(?:a|à|ao|aos|as|às|com|da|das|de|do|dos|e|em|entre|na|nas|no|nos|num|numa|o|os|ou|para|pela|pelo|por|que|sem|"
    r"seu|sua|um|uma|and|at|by|for|from|in|of|or|the|to|with|del|el|en|la|las|los|y|au|aux|des|du|et|le|les|di|il)$",
    re.I,
)


def _refazer_paragrafo(m: re.Match) -> str:
    linhas = m[0].split("\n")
    largura = max(map(len, linhas))
    minimo = 30 if len(linhas) > 3 else 40
    cortes = [_corte(cima, baixo, largura, minimo) for cima, baixo in pairwise(linhas)]
    if not _foi_cortado(m[0], linhas, cortes):
        cortes = [corte if corte == "sim" else "" for corte in cortes]
    partes = [linhas[0]]
    for corte, baixo in zip(cortes, linhas[1:]):
        if not corte:
            partes += ["\n", baixo]
            continue
        baixo = baixo.lstrip()
        partida = re.search(r"([^\W\d_]+)-$", partes[-1])
        if not partida:
            partes.append(" ")
        elif baixo[0].islower() and not _guarda_o_hifen(partida[1].lower(), re.match(r"\w+", baixo)[0].lower()):
            partes[-1] = partes[-1][:-1]  # "compu-" e "tador" se juntam; "diz-" e "se" guardam o hífen
        partes.append(baixo)
    return "".join(partes)


def _corte(cima: str, baixo: str, largura: int, minimo: int) -> str:
    """A linha de cima foi cortada por falta de espaço? "sim", "minúscula" ou "maiúscula" (talvez), "sobra" ou nada."""
    comeco = re.match(r"\s*(?!(?:\d+|[a-z]|[ivx]+)[.)]\s|[\w ]{1,20}:\s)[\"'“‘«(]*([^\W_])\S*", baixo)
    fim = max(0, len(cima) - 6)
    abreviacao = ABREVIACOES.search(cima, fim)
    if not comeco or re.match(r"\s*#+\s", cima) or (re.search(r"[.!?…।:;][\"'”’)\]]*$", cima) and not abreviacao):
        return ""
    cabia = (len(cima) + 1 + len(comeco[0])) / largura
    maiuscula = comeco[1].isupper()
    if len(cima) >= minimo and cabia >= 0.8:
        if LIGACOES.search(cima, fim) or re.search(r"[^\W\d_]-$", cima):
            return "sim"
        if abreviacao and (not maiuscula or re.search(r"(?i)\b(?:[sd]ra?s?|srta|profa?|av)\.$", cima[fim:])):
            return "sim"
    if maiuscula or comeco[1].isdigit():  # pode ser só outro parágrafo, depois de um título
        return "maiúscula" if len(cima) >= minimo and cabia >= 0.95 else ""
    return "minúscula" if len(cima) >= minimo and cabia >= 0.8 else "sobra"


def _foi_cortado(texto: str, linhas: list[str], cortes: list[str]) -> bool:
    """Prosa começa em maiúscula, tem ponto e enche as linhas. Em versos e listas, sobra espaço, ou toda linha
    começa em maiúscula ou termina em vírgula."""
    primeira = re.search(r"[^\W\d_]", texto)
    maiusculas, sobras = cortes.count("maiúscula"), cortes.count("sobra")
    minusculas = cortes.count("minúscula") + cortes.count("sim")
    virgulas = [cima.endswith(",") for cima, corte in zip(linhas, cortes) if corte]
    return bool(
        any(not ABREVIACOES.search(texto, max(0, m.end() - 6), m.end()) for m in re.finditer(r"[.!?…।](?=\s|$)", texto))
        and not (primeira and primeira[0].islower())
        and minusculas >= max(1, maiusculas, 4 * sobras)
        and not (len(virgulas) > 1 and all(virgulas))
    )


def _guarda_o_hifen(cima: str, baixo: str) -> bool:
    """Se o hífen no fim da linha é da palavra ("diz-se", "terça-feira") ou só do corte ("qua-se", "meni-nos")."""
    if re.fullmatch(
        r"segunda|terça|quarta|quinta|sexta|bem|recém|pós|pré|ex|vice|co|guarda|self|well|twenty|thirty|peut|là", cima
    ):
        return True
    if baixo in {"vous", "nous"} or (cima[-1] in "td" and baixo in {"il", "ils", "elle", "elles"}):
        return True
    if not re.fullmatch(r"se|me|te|lhes?|nos|vos|[ln]?[oa]s?", baixo):
        return False
    verbo = re.search(r"[aeio]u$|[áéêíóô]$|sse$|[aei]r$", cima) and not (baixo == "te" and cima[-1] == "r")
    if verbo or baixo in {"o", "a", "os", "as"}:
        return True
    comprida = len(cima) > 4 and not re.search(r"[áâéêíóôú]", cima)
    if baixo in {"se", "lhe", "lhes"}:
        return cima[-1] in "zm" or (comprida and cima[-1] in "ae")
    if baixo[0] == "l":
        return comprida and cima[-1] == "i"
    return baixo[0] == "n" and bool(re.search(r"m$|ão$|õe$" + ("|mo$" if baixo == "nos" else ""), cima))


def separar_frases(texto: str) -> list[str]:
    frases, inicio = [], 0
    for m in re.finditer(FIM_DE_FRASE + r"\s+", texto):
        if ABREVIACOES.search(texto, max(inicio, m.start() - 6), m.start() + 1):  # só a última palavra
            continue
        frase = texto[inicio : m.end()].strip()
        if re.fullmatch(r"\d+\.", frase):
            continue
        frases.append(frase)
        inicio = m.end()
    if resto := texto[inicio:].strip():
        frases.append(resto)
    return frases


def _partir(frase: str, maximo: int) -> list[str]:
    """Corta na última vírgula que couber; senão, no espaço; senão, à força."""
    pedacos = []
    while len(frase) > maximo:
        cabe = frase[: maximo + 1]
        corte = max(cabe.rfind(sinal, maximo // 3) for sinal in (", ", "; ", ": ")) + 1 or cabe.rfind(" ")
        if corte <= 0:
            corte = maximo
        pedacos.append(frase[:corte].rstrip())
        frase = frase[corte:].lstrip()
    return [*pedacos, frase]


# Emojis, setas, estrelas e botões. Fora o \u200d, que liga alguns emojis mas também letras do hindi.
SIMBOLOS = (
    "\U0001f000-\U0001faff\u2190-\u21ff\u2300-\u23ff\u2460-\u27bf\u2900-\u297f\u2b00-\u2bff"
    "\u203c\u2049\u20e3\u2139\ufe0f"
)


def _sem_links(texto: str) -> str:
    texto = re.sub(r"\[([^\[\]]+)\]\((?:[^()\n]|\([^()\n]*\))+\)", r"\1", texto)
    return re.sub(r"(?i)https?://\S*[^\s.,;:!?)\]>\"'”’]", "", texto)  # a pontuação do fim é da frase


def tem_fala(texto: str) -> bool:
    """Falso para o que a voz não diria: separadores, emojis, links e pausas sozinhos."""
    return bool(re.search(r"[^\W_]", re.sub(f"[{SIMBOLOS}]", "", _sem_links(PAUSA.sub(" ", texto)))))


def separar_trechos(texto: str) -> list[Trecho]:
    """Junta frases vizinhas do mesmo parágrafo até um tamanho bom de falar."""
    trechos: list[Trecho] = []
    antes = 0
    partes = PAUSA.split(juntar_linhas(texto))  # texto, número, unidade, texto, ...
    for i in range(0, len(partes), 3):
        antes = len(trechos)
        for paragrafo in _sem_links(partes[i]).split("\n"):
            falas: list[str] = []
            for frase in (p for f in separar_frases(paragrafo) for p in _partir(f, MAIOR)):
                limite = IDEAL if trechos or len(falas) > 1 else PRIMEIRO
                if falas and len(falas[-1]) < PRIMEIRO:
                    limite = MAIOR
                if falas and len(falas[-1]) + 1 + len(frase) <= limite:
                    falas[-1] += f" {frase}"
                else:
                    falas.append(frase)
            falas = [fala for fala in falas if tem_fala(fala)]
            for fala in falas:
                terminou = re.search(FIM_DE_FRASE + "$", fala)
                trechos.append(Trecho(fala, ENTRE_FRASES if terminou else NO_MEIO_DA_FRASE))
            if falas:
                trechos[-1].pausa = ENTRE_PARAGRAFOS
        if i + 1 < len(partes):
            segundos = float(partes[i + 1].replace(",", "."))
            if (partes[i + 2] or "").lower() == "ms":
                segundos /= 1000
            if len(trechos) == antes:  # no começo, ou logo depois de outra pausa
                trechos.append(Trecho("", 0.0))
            trechos[-1].pausa = min(segundos, MAXIMO_DE_PAUSA)
    if len(trechos) > antes:  # não terminou em pausa
        trechos[-1].pausa = 0.0
    return trechos


def _agrupar(pedacos: list[str], limite: int, junta: str) -> list[str]:
    """Junta vizinhos enquanto couberem no limite."""
    grupos: list[list[str]] = []
    tamanho = 0
    for pedaco in pedacos:
        tamanho += len(junta) + len(pedaco)
        if grupos and tamanho <= limite:
            grupos[-1].append(pedaco)
        else:
            grupos.append([pedaco])
            tamanho = len(pedaco)
    return [junta.join(grupo) for grupo in grupos]


def em_blocos(texto: str, maximo_de_letras: int, maximo_de_blocos: int) -> list[str]:
    """Um texto longo em blocos do Estúdio: um por parágrafo, sem perder nenhuma palavra."""
    pedacos: list[str] = []
    for paragrafo in juntar_linhas(texto).split("\n"):
        frases = [p for f in separar_frases(paragrafo) for p in _partir(f, maximo_de_letras)]
        pedacos += _agrupar(frases, maximo_de_letras, " ")
    blocos: list[str] = []
    falou = True  # o último bloco já tem fala?
    for pedaco in pedacos:
        fala = tem_fala(pedaco)
        if blocos and not (fala and falou) and len(blocos[-1]) + 1 + len(pedaco) <= maximo_de_letras:
            blocos[-1] += f"\n{pedaco}"
            falou = falou or fala
        else:
            blocos.append(pedaco)
            falou = fala
    if len(blocos) <= maximo_de_blocos:
        return blocos
    # O menor limite com que os vizinhos, juntos, cabem na quantidade: os blocos saem parelhos.
    limites = range(sum(map(len, blocos)) + len(blocos))
    limite = bisect_left(limites, True, key=lambda n: len(_agrupar(blocos, n, "\n")) <= maximo_de_blocos)
    return _agrupar(blocos, limite, "\n")


MOEDAS = {
    "R$": ("real", "reais"), "$": ("dólar", "dólares"), "US$": ("dólar", "dólares"), "U$": ("dólar", "dólares"),
    "€": ("euro", "euros"), "£": ("libra", "libras"),
}  # fmt: skip
MOEDAS_EM_INGLES = {
    "$": ("dollar", "dollars", "cent", "cents"), "£": ("pound", "pounds", "penny", "pence"),
    "€": ("euro", "euros", "cent", "cents"),
}  # fmt: skip
ESCALAS = {"k": "mil", "mi": "milhão", "bi": "bilhão", "tri": "trilhão"}
ESCALAS_EM_INGLES = {
    "k": "thousand", "m": "million", "mm": "million", "b": "billion", "bn": "billion", "t": "trillion",
    "tn": "trillion",
}  # fmt: skip
UNIDADES = {
    "km": "quilômetro", "m": "metro", "cm": "centímetro", "mm": "milímetro", "kg": "quilo", "g": "grama",
    "mg": "miligrama", "l": "litro", "ml": "mililitro", "dl": "decilitro", "min": "minuto", "s": "segundo",
    "h": "hora",
}  # fmt: skip
FRACOES = {"1/2": "meio", "1/3": "um terço", "2/3": "dois terços", "1/4": "um quarto", "3/4": "três quartos"}
DEZENAS = ("", "", "vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa")
CENTENAS = (
    "", "cento", "duzentas", "trezentas", "quatrocentas", "quinhentas", "seiscentas", "setecentas", "oitocentas",
    "novecentas",
)  # fmt: skip


def _valor(inteiro: int, centavos: int, nomes: tuple, e: str) -> str:
    um, varios, centavo, varios_centavos = nomes
    partes = []
    if inteiro or not centavos:
        partes.append(f"{inteiro} {um if inteiro == 1 else varios}")
    if centavos:
        partes.append(f"{centavos} {centavo if centavos == 1 else varios_centavos}")
    return e.join(partes)


def _dinheiro(m: re.Match) -> str:
    um, varios = MOEDAS[m[1].upper()]
    inteiro, decimais = int(m[2].replace(".", "")), m[3] or ""
    if len(decimais) > 2:  # o litro da gasolina: R$ 5,899
        return f"{inteiro},{decimais} {varios}"
    if inteiro and inteiro % 1_000_000 == 0:
        varios = f"de {varios}"
    return _valor(inteiro, int(decimais.ljust(2, "0")), (um, varios, "centavo", "centavos"), " e ")


def _dinheiro_com_escala(m: re.Match) -> str:
    numero = re.sub(r"\.(?=\d{3}(?!\d))", "", m[2]).replace(".", ",")
    escala = ESCALAS.get(m[3].lower(), m[3])
    if m[3].lower() in ESCALAS and int(numero.split(",")[0]) > 1:
        escala = escala.replace("ão", "ões")
    return f"{numero} {escala} {'' if escala.lower() == 'mil' else 'de '}{MOEDAS[m[1].upper()][1]}"


def _dinheiro_em_ingles(m: re.Match) -> str:
    nomes, inteiro, decimais, escala = MOEDAS_EM_INGLES[m[1]], m[2].replace(",", ""), m[3] or "", m[4] or m[5]
    if escala:
        return f"{inteiro}{decimais} {ESCALAS_EM_INGLES.get(escala.lower(), escala.lower())} {nomes[1]}"
    if len(decimais) not in (0, 3):
        return f"{inteiro}{decimais} {nomes[1]}"
    return _valor(int(inteiro), int(decimais[1:] or 0), nomes, " and ")


def _horas(m: re.Match) -> str:
    if m[0].endswith("H") and _lugar(m):
        return m[0]
    hora = m[1] if "," in m[1] else str(int(m[1]))
    minutos, segundos = (int(n or 0) for n in (*m.groups()[1:], 0, 0)[:2])
    texto = f"{hora} {'hora' if hora == '1' else 'horas'}"
    if segundos:
        return f"{texto}, {minutos} min e {segundos} s"
    return texto + (f" e {minutos}" if minutos else "")


def _soletrar(m: re.Match) -> str:
    return ", ".join(" ".join(grupo) for grupo in re.split(r"\D+", m[0]))


def _telefone(m: re.Match) -> str:
    de, ate = int(m[2]), int(m[3])
    if not m[1] and de < ate and (1000 <= de < ate <= 2100 or de % 100 == ate % 100 == 0):
        return m[0]  # 2020-2024 são anos, e 2000-3000 calorias, um intervalo
    return f"{m[1] or ''}{' '.join(m[2])}, {' '.join(m[3])}"


def _intervalo(m: re.Match) -> str:
    de, ate = (float(n.replace(",", ".")) for n in m.groups())
    return f"{m[1]} a {m[2]}" if de < ate else f"{m[1]}, {m[2]}"


def _lugar(m: re.Match) -> bool:
    """ "Turma 2H", "bloco 3H" e "assento 12H" não são horas."""
    lugares = r"turma|bloco|sala|assento|poltrona|apartamento|apto|quadra|lote|casa|portão|ala|fila|série"
    return bool(re.search(rf"(?i)\b(?:{lugares})\s+$", m.string[max(0, m.start() - 15) : m.start()]))


def _graus(m: re.Match) -> str:
    antes = m.string[max(0, m.start() - 8) : m.start()]
    if "º" in m[0] and len(m[1]) == 1 and (_lugar(m) or re.search(r"(?i)\b(?:[dn]?os?|aos?|alunos?)\s+$", antes)):
        return m[0]  # os alunos do 3ºC
    return f"{m[1]} {'grau' if m[1] == '1' else 'graus'}{' Fahrenheit' if m[2] == 'F' else ''} "


def _abreviada(m: re.Match) -> str:
    return (ABREVIADAS | ANTES_DE_NUMERO)[m[m.lastindex].lower()]


def _romano(m: re.Match) -> str:
    sobrenome = re.match(rf"\.\s+(?!{COMECO})(?:d[aeo]s?\s+)?[A-ZÀ-Ú]", m.string[m.end() : m.end() + 20])
    if len(m[2]) == 1 and sobrenome and re.fullmatch(REIS, m[1]):  # "Maria V. Santos" é inicial
        return m[0]
    valores = [{"I": 1, "V": 5, "X": 10, "L": 50}.get(letra, 100) for letra in m[2]]
    numero = sum(-v if v < max(valores[i:]) else v for i, v in enumerate(valores))
    # Reis, papas e séculos vão até o décimo como ordinais: "Pedro segundo", "Bento dezesseis".
    ordinal = numero <= 10 and not re.match(DIVISOES, m[1], re.I)
    return f"{m[1]} {numero}" + (("ª" if m[1] in {"Elizabeth", "Isabel", "Maria"} else "º") if ordinal else "")


def _vezes(m: re.Match) -> str:
    return "1 vez" if m[1] == "1" else f"{m[1]} vezes"


def _por(m: re.Match) -> str:
    """O "x" entre dois números é placar, conta ou medida ("3x4", "escala 6x1"), conforme o que está em volta."""
    antes, depois = m.string[max(0, m.start() - 40) : m.start()], m.string[m.end() : m.end() + 30]
    if re.search(r"(?i)(?:quanto (?:é|dá|são)|calcul[ea]r?|tabuada\W*)\s*$", antes) or re.match(r" (?:é|dá|são)\b", depois):
        return f"{m[1]} vezes {m[2]}"
    coisa = r"(?i)\b(?:escala|carros?|jipe|picape|caminhonete|tração|quadra|basquete|fotos?|formato|piso|azulejo|tela|mesa) $"
    jogo = r"(?i)\b(?:placar|jog\w+|partida|venc\w+|ganh\w+|perd\w+|empat\w+|gols?|golea\w+|derrot\w+|clássico)\b"
    times = re.search(r"[A-ZÀ-Ú][\w-]+ $", antes) and re.match(r" [A-ZÀ-Ú]", depois)
    placar = times or (re.search(jogo, antes + "|" + depois) and not re.search(coisa, antes))
    return f"{m[1]} {'a' if placar else 'por'} {m[2]}"


def _fracao(m: re.Match) -> str:
    feminina = re.match(rf"\s*(?:{UMA}|{VARIAS})\b", m.string[m.end() :], re.I)
    fracao = "meia" if m[2] == "1/2" and feminina else FRACOES[m[2]]
    return f"{m[1]} e {fracao}" if m[1] else fracao


def _medida(m: re.Match) -> str:
    numero, mil, unidade, potencia, por = m.groups()
    s = "" if not mil and float(numero.replace(",", ".")) < 2 else "s"
    nome = f"{numero}{mil or ''} {UNIDADES[unidade.lower()]}{s}"
    if potencia:
        nome += f" {'quadrado' if potencia in '²2' else 'cúbico'}{s}"
    return nome + (f" por {UNIDADES.get(por.lower(), por)}" if por else "")


def _feminino(m: re.Match) -> str:
    """ "2 horas" se lê "duas horas"; "200 pessoas", "duzentas pessoas"."""
    centena, resto = divmod(int(m[0]), 100)
    dezena, unidade = divmod(resto, 10)
    if centena < 2 and (unidade not in (1, 2) or dezena == 1):
        return m[0]
    partes = [CENTENAS[centena]]
    if unidade in (1, 2) and dezena != 1:
        partes += [DEZENAS[dezena], ("uma", "duas")[unidade - 1]]
    elif resto:
        partes.append(str(resto))
    return " e ".join(filter(None, partes))


MOEDA = r"(?i)(?<![\w$])(R\$|US\$|U\$|\$|€|£)\s*"
ESCALA = r"\s*(mil|k|(?:mi|bi|tri)(?:lh(?:ão|ões))?)\b"
JA_ESCRITA = r"(?:\s+(?:de\s+)?(?:reais|real|dólares|dólar|euros?|libras?)\b)?"  # "R$ 10 reais"
COM_ORDINAL = (
    r"lugar(?:es)?|colocados?|andar(?:es)?|turnos?|anos?|dias?|semestres?|bimestres?|trimestres?|grau|tempos?|"
    r"passos?|capítulos?|episódios?|ciclos?|períodos?|filhos?|lotes?|pisos?|parágrafos?|"
    r"de (?:janeiro|fevereiro|março|abril|maio|junho|julho|agosto|setembro|outubro|novembro|dezembro)"
)
COM_ORDINAL_FEMININO = (
    r"vias?|parcelas?|séries?|fases?|turmas?|edição|vez|partes?|filhas?|cláusulas?|colocadas?|rodadas?|etapas?|"
    r"temporadas?|aulas?|varas?|divisão|semanas?"
)
DIVISOES = r"capítulos?|incisos?|títulos?|salmos?|livros?|volumes?|tomos?|partes?|atos?|cenas?|fases?|artigos?|anexos?"
REIS = r"Pedro|João|Paulo|Luís|Henrique|Pio|Leão|Bento|Elizabeth|Isabel|Maria|Carlos|Filipe|Afonso|Napoleão|Jorge"
# Palavras femininas comuns depois de número. Uma lista, porque "sala 2 apenas" também termina em "as".
UMA = r"hora|pessoa|xícara|colher|vez|semana|unidade|gota|fatia|pitada|tonelada|libra|noite|lata|garrafa|dúzia"
VARIAS = (
    r"horas|pessoas|xícaras|colheres|vezes|semanas|unidades|gotas|fatias|pitadas|toneladas|libras|noites|latas|"
    r"garrafas|dúzias|páginas|folhas|caixas|casas|palavras|letras|linhas|partes|parcelas|mulheres|crianças|meninas|"
    r"famílias|empresas|cidades|escolas|lojas|mesas|cadeiras|camas|vagas|mortes|vítimas|músicas|fotos|mensagens|"
    r"perguntas|respostas|questões|opções|aulas|provas|etapas|fases|calorias|vias|gemas|claras|maçãs|bananas|"
    r"cebolas|batatas|cenouras"
)
# Depois de "Sr." ou "Cia.", uma destas começa outra frase, e o ponto fica.
COMECO = r"(?-i:O|A|Os|As|Ele|Ela|Eles|Elas|Eu|Como|Depois|Em|Que|Mas|E|No|Na|Quando|Se|Não|Foi|Já|Hoje|Então)\b"
NUMERO = r"\d+(?:,\d+)?"
HORA = r"([01]?\d|2[0-4])"
DOM = r"Pedro|João|Manuel|Afonso|Sebastião|Henrique|Dinis|José|Miguel|Luís|Quixote|Casmurro"

# O que o espeak lê errado em português: "R$ 25,90" virava "real, dólar 25,90". A ordem importa.
POR_EXTENSO = (
    # Ordinais: "n.º 5", "3.º andar" e o sinal de grau no lugar do "º"
    (r"(?i)\bn\.?\s?[º°](s?)\.?\s*", r"número\1 "),
    (r"(?<=\d)\.(?=[ºª°])", ""),
    (rf"(?i)\b(\d{{1,3}})[°º](?=\s*(?:{COM_ORDINAL_FEMININO})\b)", r"\1ª"),
    (rf"(?i)\b(\d{{1,3}})°(?=(?:\s+e\s+\d+°)?\s*(?:{COM_ORDINAL})\b)", r"\1º"),
    (r"(?i)(\b(?:[nd]?o|dia|artigos?|parágrafos?)\s+|\barts?\.?\s*|§\s*|\bem\s+(?=[12]°))(\d+)°(?!\s*[CF]\b)", r"\1\2º"),
    (r"(?<=\d\d)º(?=\s[CF]\b)|(?<=,\d)º|(?<=\ba \d\d\d)º", "°"),
    (r"§§\s*", "parágrafos "),
    (r"§\s*", "parágrafo "),
    # Abreviações: o ponto some, a não ser no fim da frase
    (r"(?i)\b(dr|sr|prof)\.?ª\.?", r"\1a."),
    (r"(?<!& )\bCIA\b|\bSR\b(?!\.)", lambda m: " ".join(m[0])),  # siglas; "Cia." e "Sr." são outra coisa
    (r"(?i)\bjr\.(?=\s+(?-i:[A-ZÀ-Ú]))", "júnior."),  # vem depois do nome: a maiúscula já é outra frase
    (rf"(?i)\b({'|'.join(ABREVIADAS)})\.(?![\"'”’)\]\s]*$|\.|\s+{COMECO})", _abreviada),
    (rf"(?i)\b({'|'.join(ABREVIADAS)})(?=\.)|(?-i:\b([Ss]rs?|[Ss]ras?|[Ss]rta|[Dd]ra?)\b)", _abreviada),
    (rf"(?i)\b({'|'.join(ANTES_DE_NUMERO)})\.(?=\s*(?:\d|(?-i:[IVXL]+)\b))", _abreviada),
    (r"(?i)\bltda\b", "limitada"),
    (r"\bPe\.(?=\s+[A-ZÀ-Ú])", "padre"),
    (rf"\bD\.(?=\s+(?:{DOM})\b)", "dom"),
    (r"\bD\.(?=\s+(?:Maria|Ana|Teresa|Isabel|Leopoldina|Helena|Rosa|Lúcia)\b)", "dona"),
    (r"(?<![A-Z]\.\s)\bR\.(?=\s+(?:d[aeo]s?\s+)?[A-ZÀ-Ú][^.,]{2,40},\s*(?:número|\d)(?!\d* anos))", "rua"),
    (r"(?i)(?<!\S)([pcs])/(?=\s?[^\W\d]{2})\s?", lambda m: {"p": "para ", "c": "com ", "s": "sem "}[m[1].lower()]),
    (r"(?i)(?<!\S)s/n\b", "sem número"),
    (r"(?<=\d)\s?p\.\s?p(?:\.(?!\s*$))?", " pontos percentuais"),
    # Romanos: ele lia "VI" como o verbo e "XL" pelo tamanho da camisa
    (
        rf"\b((?i:{DIVISOES}|séculos?)|{REIS}) (?=[IVX]|XL|LX)((?:XC|XL|L?X{{0,3}})(?:IX|IV|V?I{{0,3}}))(?<=[IVXL])\b",
        _romano,
    ),
    (r"\b(I{1,2})(?= Guerra)", lambda m: f"{len(m[1])}ª"),
    # CPF, CNPJ, RG, CEP e telefone, algarismo por algarismo
    (r"\b(?:\d{3}\.\d{3}\.\d{3}-\d\d|\d\d\.\d{3}\.\d{3}(?:/\d{4}-\d\d|-\d)|\d\d\.?\d{3}-\d{3})\b(?!-)", _soletrar),
    (r"(\(\d\d\)\s*)?(?<![\d-])(\d{4,5})-(\d{4})(?![\d-])", _telefone),
    # Dinheiro e milhares
    (r"(?i)(?<![\w.,])(\d{1,3})\s?x\s+(?:de\s+)?(?=(?:R|US?)\$)", lambda m: f"{_vezes(m)} de "),
    (MOEDA + r"(\d+(?:\.\d{3})*(?:[.,]\d+)?)" + ESCALA + JA_ESCRITA, _dinheiro_com_escala),
    (MOEDA + r"(\d+(?:\.\d{3}(?!\d))*)(?:[.,](\d+))?" + JA_ESCRITA, _dinheiro),
    (r"(?<=reais|tavos)\s?/\s?(\w+)", lambda m: f" por {UNIDADES.get(m[1].lower(), m[1])}"),
    (r"(?<![\d.,])[1-9]\d{0,2}(?:\.\d{3})+(?!\d|\.\d)", lambda m: m[0].replace(".", "")),
    # Frações, menos as que podem ser data: "dia 1/2"
    (
        rf"(?i)(?<!\bdia )(?<!\bem )(?<![\d/.,])(?:(\d+) )?(1/[234]|[23]/[34])(?![\d/])(?<!2/4)(?<!3/3)"
        rf"(?=\s+(?:de|d[ao]s?|del[ae]s?|copos?|litros?|quilos?|{UMA}|{VARIAS})\b)"
        r"(?!\s+(?:de (?:manhã|tarde|noite)|d(?:e|[ao]s?)\s+\d+\s?(?:h|:\d)))",
        _fracao,
    ),
    # O "x" de medidas, contas, placares e parcelas
    (r"(?i)(?<=\d)(\s?(?:cm|mm|m))\s?x\s?(?=\d)", r"\1 por "),
    (rf"(?i)(?<=\d)\s?x\s?(?={NUMERO}(?:\s?x\s?{NUMERO})?\s?(?:cm|mm|m)\b)", " por "),
    (rf"(?i)(?<=\d)\s?x\s?(?={NUMERO}\s*=)", " vezes "),
    (r"(?i)(?<![\w.,])(\d{1,2})\s?x\s?(\d{1,2})(?!\w|[.,]\d)", _por),
    (r"(?i)(?:(?<=\bem )|(?<=\baté ))(\d{1,3})x\b", _vezes),
    (r"(?i)(?<![\w.,])(\d{1,3})x(?=\s+(?:de|sem|no|na|com|mais|por|ao|maior|menor|\d)\b)", _vezes),
    # Horas: sem o "h", "8:00" só depois de "às" e parecidos, porque pode ser o tempo de um vídeo
    (rf"(?i)(?<![\d.,:]){HORA}:([0-5]\d)\s?h(?:r?s)?\b", _horas),
    (r"(?<![\d.,:])(\d{1,2}):00(?=\s*min)", lambda m: str(int(m[1]))),
    (
        rf"(?i)(\b(?:às|as|à|das?|até|pelas?|entre)\s+){HORA}:00(?![\d:])(?:(\s+e\s+){HORA}:00(?![\d:]))?",
        lambda m: m[1] + " e ".join(f"{int(h)} hora{'s' * (int(h) != 1)}" for h in (m[2], m[4]) if h),
    ),
    (rf"(?i)(?<![\d.,:]){HORA}:(00)(?=\s+às\s+\d)", _horas),
    (rf"(?<![\d.,:])(?!0){HORA}:(00)(?=[-–]\d\d?:[0-5]\d(?![\d:]))", _horas),
    (rf"(horas\s?[-–—]\s?){HORA}:00(?![\d:])", lambda m: f"{m[1]}{int(m[2])} horas"),
    (rf"(?<![\d.,:])({NUMERO})(?:\s?h(?:r?s)?|H(?:R?S)?)(?:([0-5]\d)(?:m|min)?(?:([0-5]\d)s)?)?\b", _horas),
    # Porcentagem e graus
    (r"(?<=\d)\s*%", " por cento"),
    (r"(?<=por cento )a\.([am])(?:\.(?!\s*$))?", lambda m: "ao ano" if m[1] == "a" else "ao mês"),
    (rf"(?<!\d)({NUMERO})\s?(?:°\s?[CF]?|º[CF])\s?[-–]\s?(?={NUMERO}\s?[°º])", r"\1 a "),
    (rf"(?<!\d)({NUMERO})\s*(?:°|º(?=[CF]\b))(?:\s*(?:graus?|([CF]))\b)?", _graus),
    # O hífen entre números virava "menos": expediente, datas, intervalos e placares
    (r"(horas?(?: e \d+)?)[-–](?=\d)", r"\1 às "),
    (r"(?<=reais|cento|tavos)\s?[-–]\s?(?=\d)", " a "),
    (r"\b\d+(?:-\d+){2,}\b(?!\s*=)", lambda m: m[0].replace("-", ", ")),
    (rf"(?<!\d)({NUMERO})(\s?(?:km|kg|cm|mm|m[lL]|mg|g|m|min))[-–](?={NUMERO}\2\b)", r"\1 a "),
    (rf"(?<![\w.,-])({NUMERO})[-–]({NUMERO})(?![\d-]|\s*=)", _intervalo),
    # Medidas. "4g" e "5g" sem "de" são a internet.
    (r"(?<![\w.,])(\d)m(\d\d)\b", lambda m: f"{m[1]} metro{'s' * (m[1] > '1')} e {m[2]}"),
    (
        rf"(?<!\banos )(?<![\w.,:/])(?![345]g\b(?! de\b))({NUMERO})( mil)?\s?"
        r"([kKcm]?m|KM|[kKm]?g|K[Gg]|m?[lL]|min|s)([²³]|(?<=m)[23]\b)?(?:/(\w+))?(?![\w/²³])",
        _medida,
    ),
    # O número concorda com a palavra: "2 horas", "às 2 da tarde", "200 pessoas"
    (rf"(?i)(?<![\w.,:/-])1(?=(?: em 1| e meia)? (?:{UMA})\b)", "uma"),
    (rf"(?i)(?<!\bdia )(?<![\w.,:/-])\d{{1,3}}(?=(?: (?:a|e|ou|em) \d+| e meia)?(?: mil)? (?:{VARIAS})\b)", _feminino),
    (r"(?i)(?:(?<=\b[àad]s )|(?<=\b[dn]as )|(?<=\bpelas ))\d{1,3}\b(?!\s?%|/|[.,]\d)", _feminino),
    (r"(?i)(?<=\bà )1\b(?!\s?%|/|[.,]\d)", "uma"),
    # Siglas que ele lia como palavra, e palavras que ele soletrava
    (
        r"\b(?:ABNT|AM|BNDES|CDI|CM|CPI|CV|DC|DNA|FMI|GPU|HBO|HDMI|IBGE|ICMS|IGPM|IMC|IML|INSS|IPCA|IPTU|IPVA|IRPF|LCA"
        r"|LCI|MC|MD|MDC|ML|MMA|RNA|TDAH|UFC|UFMG|UFRJ|UFSC|URL|XL|XXL)\b",
        lambda m: " ".join(m[0]).replace("E", "É"),
    ),
    (r"\bMEC\b", "méqui"),
    (r"\b(?:AIDS|DI|LED|LI|MI|MIX|PIS|PIX|PUC|SAC|SUS|VIP)\b", lambda m: m[0].lower()),
    (r"\baids\b", "aidis"),
    # Sozinho entre pontuação, "É" virava "é agudo"
    (r"(?i)(^|[^\w\s]\s*)([éêô])(?=\s*(?:[^\w\s]|$))", r"\1\2h"),
)

# Como cada idioma diz os sinais que o espeak dele cala.
VEZES = {"es": "por", "it": "per", "hi": "गुणा"}
MENOS = {"pt-br": "menos", "es": "menos", "fr-fr": "moins", "it": "meno", "hi": "माइनस"}


def limpar(texto: str, idioma: str) -> str:
    """Tira o que não se fala (marcação, links e emojis) e escreve por extenso o que a voz lê errado."""
    texto = re.sub(r"\s+", " ", unicodedata.normalize("NFC", texto))
    texto = re.sub("[ﬀ-ﬆ]", lambda m: unicodedata.normalize("NFKC", m[0]), texto)  # "fi" e "fl" grudados, dos PDFs
    texto = _sem_links(texto)
    texto = re.sub(r"^\s*(?:[-*•]|#+)\s+", "", texto)
    texto = re.sub(r"(?<=\d)(\s?)\*{1,2}\1(?=\d)", f" {VEZES.get(idioma, '×')} ", texto)  # e não o negrito: "*5* 10"
    texto = re.sub(r"(?<=[^\W_])_+(?=[^\W_])", " ", texto)
    texto = re.sub(r"[*_`]+|(?<!\w)#+(?!\d)|#{2,}", "", texto)
    if numero := {"pt": "número", "en": "number"}.get(idioma[:2]):
        texto = re.sub(r"(?<!\w)#(?=\d)", f"{numero} ", texto)
    texto = re.sub(f"[{SIMBOLOS}]+", " ", texto)
    menos = f" {MENOS.get(idioma, 'minus')} "
    texto = re.sub(rf"(?<=[\dxy])\s?[-–−]\s?(?={NUMERO}\s?=)", menos, texto)
    if idioma == "pt-br":
        texto = re.sub(
            rf"(?i)(\b(?:quanto (?:é|dá|são)|calcul[ea]r?|resolva)\s+{NUMERO})\s?[-–−]\s?(?=\d)"
            rf"|(?<=\d)\s?[-–−]\s?(?={NUMERO}\s+(?:dá|é igual)\b)",
            lambda m: (m[1] or "") + menos,
            texto,
        )
    texto = re.sub(r"(?<=\S)\s+[–-]+\s+(?=\S)", " — ", texto)  # só o travessão faz a Kokoro parar
    texto = re.sub(r"[।॥]", ".", texto)  # e ela não conhece o ponto do hindi
    if idioma == "pt-br":
        for errado, certo in POR_EXTENSO:
            texto = re.sub(errado, certo, texto)
    elif idioma.startswith("en-"):
        texto = re.sub(
            r"(?i)(?<![\w$])(?:US)?([$£€])\s*(\d+(?:,\d{3})*)(\.\d+)?"
            r"(?:[\s-]*(thousand|million|billion|trillion)\b|(k|mm?|bn?|tn?)\b)?(?!\w)",
            _dinheiro_em_ingles,
            texto,
        )
    texto = re.sub(r"(?<!\s)\s+(?=[.,…](?:\s|$))", "", texto)
    return re.sub(r"\s+", " ", texto).strip()


# A Kokoro foi treinada com um símbolo só para estes sons; o espeak escreve dois.
# Tabelas do misaki, o conversor oficial dela (Apache 2.0).
SONS = {
    "a^ɪ": "I", "a^ʊ": "W", "d^z": "ʣ", "d^ʒ": "ʤ", "e^ɪ": "A", "o^ʊ": "O",
    "ə^ʊ": "Q", "s^s": "S", "t^s": "ʦ", "t^ʃ": "ʧ", "ɔ^ɪ": "Y",
}  # fmt: skip
SONS_INGLES = {
    "ʔˌn\u0329": "ʔn", "ʔn\u0329": "ʔn", "a^ɪ": "I", "a^ʊ": "W", "d^ʒ": "ʤ", "e^ɪ": "A", "t^ʃ": "ʧ",
    "ɔ^ɪ": "Y", "ə^l": "ᵊl", "ʲo": "jo", "ʲə": "jə", "e^ə": "ɛː", "ə^ʊ": "Q", "o^ʊ": "O",
    "e": "A", "ʲ": "", "ɚ": "əɹ", "r": "ɹ", "x": "k", "ç": "k", "ɐ": "ə", "ɬ": "l", "\u0303": "",
}  # fmt: skip

_espeak: dict = {}
_trava = threading.Lock()  # o espeak não aceita duas frases ao mesmo tempo


def fonemas(texto: str, idioma: str) -> str:
    with _trava:
        if idioma not in _espeak:
            from phonemizer.backend import EspeakBackend

            _espeak[idioma] = EspeakBackend(
                idioma, preserve_punctuation=True, with_stress=True, tie="^", language_switch="remove-flags"
            )
        sons = _espeak[idioma].phonemize([texto])[0].strip()
    ingles = idioma.startswith("en-")
    for antes, depois in (SONS_INGLES if ingles else SONS).items():
        sons = sons.replace(antes, depois)
    if ingles:
        sons = re.sub(r"(\S)\u0329", r"ᵊ\1", sons)
        if idioma == "en-gb":
            sons = sons.replace("iə", "ɪə")
        else:
            sons = sons.replace("ɜːɹ", "ɜɹ").replace("ɜː", "ɜɹ").replace("ɪə", "iə").replace("ː", "")
            sons = sons.replace("ɾ", "T").replace("ʔ", "t")
        return sons.replace("^", "").replace("o", "ɔ")
    return sons.replace("^", "").replace("-", "")
