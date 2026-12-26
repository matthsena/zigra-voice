import re
import textwrap
import time
import unicodedata

import pytest

from super_voz.texto import em_blocos, fonemas, juntar_linhas, limpar, separar_trechos, tem_fala


def test_junta_frases_curtas_e_separa_paragrafos():
    trechos = separar_trechos("Oi! Tudo bem? O Dr. Silva chegou agora há pouco.\n\nOutro parágrafo.")
    assert [t.texto for t in trechos] == ["Oi! Tudo bem? O Dr. Silva chegou agora há pouco.", "Outro parágrafo."]
    assert trechos[0].pausa > 0.5 and trechos[1].pausa == 0


def test_texto_longo_vira_varios_trechos_sem_perder_nada():
    texto = "A feira abre cedo e fecha tarde. " * 40
    trechos = separar_trechos(texto)
    assert " ".join(t.texto for t in trechos) == texto.strip()
    assert len(trechos[0].texto) <= 80  # o primeiro é menor, para o som começar logo
    assert all(len(t.texto) <= 200 for t in trechos)


@pytest.mark.parametrize("marca", ["[pausa 1,5s]", "[pausa 1.5]", '<break time="1.5s" />', "[PAUSA 1.5 s]"])
def test_pausa_pedida_no_texto(marca):
    antes, depois = separar_trechos(f"Primeiro. {marca} Depois.")
    assert (antes.texto, antes.pausa, depois.texto) == ("Primeiro.", 1.5, "Depois.")


def test_pausa_no_comeco_no_fim_e_exagerada():
    assert [t.pausa for t in separar_trechos("[pausa 1s] Oi. [pausa 2s]")] == [1.0, 2.0]
    assert separar_trechos("Oi. [pausa 999s]")[0].pausa == 10


@pytest.mark.parametrize("vazio", ["", "   \n ", "...", "!?"])
def test_nada_para_falar(vazio):
    assert not any(t.texto for t in separar_trechos(vazio))


def test_limpa_marcacao_e_le_valores():
    assert limpar("**Custa** R$ 25,90 às 14h30 😀", "pt-br") == "Custa 25 reais e 90 centavos às 14 horas e 30"
    assert limpar("Veja [o site](https://x.y) https://x.y", "pt-br") == "Veja o site"
    assert limpar("It is 14h30", "en-us") == "It is 14h30"


def test_sons_que_a_kokoro_conhece():
    assert "ʧ" in fonemas("noite", "pt-br") and "ʤ" in fonemas("dia", "pt-br")
    assert "T" in fonemas("better", "en-us") and "ː" not in fonemas("water", "en-us")
    assert "^" not in fonemas("the boats go there", "en-gb")


def letras(texto):
    return re.sub(r"\s", "", texto)


@pytest.mark.parametrize(
    ("escrito", "lido"),
    [
        # dinheiro
        ("R$ 10,5", "10 reais e 50 centavos"),
        ("R$ 0,5", "50 centavos"),
        ("R$ 0,05 ou R$ 1,00", "5 centavos ou 1 real"),
        ("R$ 1.234,56", "1234 reais e 56 centavos"),
        ("R$ 5,899 o litro", "5,899 reais o litro"),
        ("R$ 1.000.000,00", "1000000 de reais"),
        ("R$ 10 reais", "10 reais"),
        ("R$ 500mil", "500 mil reais"),
        ("R$ 10k", "10 mil reais"),
        ("R$ 1 trilhão", "1 trilhão de reais"),
        ("R$ 1.5 milhão", "1,5 milhão de reais"),
        ("R$ 2,345 bilhões", "2,345 bilhões de reais"),
        ("R$ 3 mi de reais", "3 milhões de reais"),
        ("US$ 100, $ 50 e € 30,00", "100 dólares, 50 dólares e 30 euros"),
        ("Foram 1.500. Só 1.500km", "Foram 1500. Só 1500 quilômetros"),
        ("192.168.0.100", "192.168.0.100"),
        # horas
        ("às 10:15h", "às 10 horas e 15"),
        ("às 20:00h", "às 20 horas"),
        ("em até 48h", "em até 48 horas"),
        ("das 8:00 às 18:00", "das 8 horas às 18 horas"),
        ("8h-18h", "8 horas às 18 horas"),
        ("10hs e 14H30", "10 horas e 14 horas e 30"),
        ("2,05h e 1.000h de uso", "2,05 horas e 1000 horas de uso"),
        ("à 1h, às 2h30 e às 21:30", "à uma hora, às duas horas e 30 e às vinte e uma:30"),
        ("João 3:16 e João 2:15", "João 3:16 e João 2:15"),
        ("H1N1, B12 e sala 3 H", "H1N1, B12 e sala 3 H"),
        # graus e ordinais
        ("1° lugar no 3° andar", "1º lugar no 3º andar"),
        ("1° de maio, no dia 1° cedo", "1º de maio, no dia 1º cedo"),
        ("art. 5°, § 1°", "artigo 5º, parágrafo 1º"),
        ("Faz 30° à sombra", "Faz 30 graus à sombra"),
        ("30°Celsius, 68°F e 25ºC.", "30 graus Celsius, 68 graus Fahrenheit e 25 graus."),
        ("1°C ou 0,1°C", "1 grau ou 0,1 graus"),
        ("a turma do 1º C", "a turma do 1º C"),
        ("Lei n.º 5, n° 6 e nºs 7 e 8", "Lei número 5, número 6 e números 7 e 8"),
        ("3.º andar, 2.ª via", "3º andar, 2ª via"),
        # abreviações
        ("O Sr. João e a Sra. Maria", "O senhor João e a senhora Maria"),
        ("A Srta. Lima e o Sr João", "A senhorita Lima e o senhor João"),
        ("Bom dia, Sr.", "Bom dia, senhor."),
        ("Chame o Dr.!", "Chame o doutor!"),
        ("Profª Ana e Dr.ª Lia", "professora Ana e doutora Lia"),
        ("Pe. José", "padre José"),
        ("Recife, PE. A cidade", "Recife, PE. A cidade"),
        ("Souza Ltda.", "Souza limitada."),
        ("pág. 5 do cap. 2", "página 5 do capítulo 2"),
        ("O Cap. Nascimento", "O Cap. Nascimento"),
        # números com hífen
        ("(11) 98765-4321", "(11) 9 8 7 6 5, 4 3 2 1"),
        ("3333-4444", "3 3 3 3, 4 4 4 4"),
        ("CEP 01310-100", "CEP 0 1 3 1 0, 1 0 0"),
        ("CPF 123.456.789-00", "CPF 1 2 3, 4 5 6, 7 8 9, 0 0"),
        ("CNPJ 12.345.678/0001-90", "CNPJ 1 2, 3 4 5, 6 7 8, 0 0 0 1, 9 0"),
        ("2020-2024 e 2020–2024", "2020 a 2024 e 2020 a 2024"),
        ("20-25°C, 10-20%", "20 a 25 graus, 10 a 20 por cento"),
        ("2024-12-25", "2024, 12, 25"),
        ("7-1 na conta 12345-6", "7, 1 na conta 12345, 6"),
        ("10-5=5, Covid-19 e -3", "10 menos 5=5, Covid-19 e -3"),
        # siglas
        ("O IBGE e o INSS", "O I B G É e o I N S S"),
        ("100% do CDI", "100 por cento do C D I"),
        ("MC Livinho", "M C Livinho"),
        ("EU LI O MIX", "EU li O mix"),
    ],
)
def test_le_por_extenso_em_portugues(escrito, lido):
    assert limpar(escrito, "pt-br") == lido


FRASES = """
no dia 2 às 14h => no dia 2 às 14 horas
Dia 21 às 14h com o Dr. Lima. => Dia 21 às 14 horas com o doutor Lima.
A loja 2 abre às 9h e a loja 1 às 10h. => A loja 2 abre às 9 horas e a loja 1 às 10 horas.
Embarque no portão 22 às 6h15. => Embarque no portão 22 às 6 horas e 15.
Aula 1 às 8:00. => Aula 1 às 8 horas.
das 2 às 4h => das duas às 4 horas
das 22h às 2h => das vinte e duas horas às duas horas
de 1 a 2 horas => de uma a duas horas
Entregamos em até 72h. => Entregamos em até setenta e duas horas.
O curso tem 200 horas. => O curso tem duzentas horas.
Às 2 da tarde, à 1 da manhã e às 2 e meia. => Às duas da tarde, à uma da manhã e às duas e meia.
Vieram 2 pessoas e 1 criança. => Vieram duas pessoas e 1 criança.
Foram 32 mil pessoas. => Foram trinta e duas mil pessoas.
12 pessoas em 112 lojas => 12 pessoas em 112 lojas
Contratou o Neymar Jr. O time comemorou. => Contratou o Neymar júnior. O time comemorou.
O Neymar Jr. fez gol. => O Neymar júnior fez gol.
Bom dia, Sr. Como vai o senhor? => Bom dia, senhor. Como vai o senhor?
Trabalhei na Cia. Depois fui para a Vale. => Trabalhei na companhia. Depois fui para a Vale.
Seu pai é o Dr. A mãe é a Dra. Os dois são médicos. => Seu pai é o doutor. A mãe é a doutora. Os dois são médicos.
Cia. Siderúrgica Nacional => companhia Siderúrgica Nacional
O espião era da CIA. => O espião era da C I A.
Documentos da CIA. Segundo eles, nada mudou. => Documentos da C I A. Segundo eles, nada mudou.
Eu trabalho na Toyota SR Motors. => Eu trabalho na Toyota S R Motors.
SR. JOÃO => senhor JOÃO
Quanto é 8-3? => Quanto é 8 menos 3?
A conta 15-7 dá 8. => A conta 15 menos 7 dá 8.
Calcule 100-45. => Calcule 100 menos 45.
Quanto é 10 - 5? => Quanto é 10 menos 5?
8 - 3 = 5 => 8 menos 3 = 5
Resolva: 2x - 4 = 0. => Resolva: 2x menos 4 = 0.
7-1 na conta 12345-6 => 7, 1 na conta 12345, 6
*Sexta, 12/05* 20h no teatro => Sexta, 12/05 20 horas no teatro
**Passo 1** 2 xícaras de farinha => Passo 1 duas xícaras de farinha
*R$ 50* 10% de desconto => 50 reais 10 por cento de desconto
3 * 4 = 12 => 3 × 4 = 12
2**3 => 2 × 3
Temperatura: 15°-25°C hoje. => Temperatura: 15 a 25 graus hoje.
Mínima e máxima: 15ºC-25ºC. => Mínima e máxima: 15 a 25 graus.
O vídeo tem 5:00 minutos. => O vídeo tem 5 minutos.
Aos 2:00 do vídeo, veja. => Aos 2:00 do vídeo, veja.
Pausa de 1:00 entre as séries. => Pausa de 1:00 entre as séries.
00:00 Introdução => 00:00 Introdução
[0:00 - 0:15] Abertura => [0:00 — 0:15] Abertura
das 8:00 às 18:00 => das 8 horas às 18 horas
8:00 às 18:00 => 8 horas às 18 horas
Aberto 8:00-18:00 => Aberto 8 horas às 18 horas
entre 8:00 e 10:00 => entre 8 horas e 10 horas
à 1:00 => à uma hora
Capítulo XL => Capítulo 40
Tamanho XL => Tamanho X L
D. João VI. => dom João 6º.
Dom Pedro II e Bento XVI => Dom Pedro 2º e Bento 16
No século VI, no século XXI => No século 6º, no século 21
inciso VI do art. 5º => inciso 6 do artigo 5º
A II Guerra Mundial => A 2ª Guerra Mundial
Consome 2000-3000 calorias por dia. => Consome 2000 a 3000 calorias por dia.
Salários de 1500-2500 reais. => Salários de 1500 a 2500 reais.
Ligue 3333-4444 => Ligue 3 3 3 3, 4 4 4 4
A 1° parcela vence dia 10. => A 1ª parcela vence dia 10.
Aluno da 5° série. => Aluno da 5ª série.
Ficou em 1° e o rival em 2°. => Ficou em 1º e o rival em 2º.
Parágrafo 1° - O prazo => Parágrafo 1º — O prazo
A temperatura chega a 30º C hoje. => A temperatura chega a 30 graus hoje.
Febre de 38,5º. => Febre de 38,5 graus.
São 3 kg, 500 g e 20 cm. => São 3 quilos, 500 gramas e 20 centímetros.
Corri 5 km em 25 min e 30 s. => Corri 5 quilômetros em 25 minutos e 30 segundos.
A velocidade era de 120 km/h. => A velocidade era de 120 quilômetros por hora.
O terreno tem 1.200 m² e custa R$ 350.000,00. => O terreno tem 1200 metros quadrados e custa 350000 reais.
Meço 1,80m e peso 75kg. => Meço 1,80 metro e peso 75 quilos.
Meço 1m80 => Meço 1 metro e 80
Tempo de 2h15min30s na maratona. => Tempo de duas horas, 15 minutos e 30 segundos na maratona.
Internet 5G, 5g e 5g de fermento => Internet 5G, 5g e 5 gramas de fermento
10-15km e 5kg-6kg => 10 a 15 quilômetros e 5 a 6 quilos
R$ 5,90/kg e R$ 100/mês => 5 reais e 90 centavos por quilo e 100 reais por mês
Use 1/2 xícara de açúcar. => Use meia xícara de açúcar.
1/4 de xícara e 3/4 de água, 1/2 copo => um quarto de xícara e três quartos de água, meio copo
Cerca de 2/3 dos votos, 1/3 delas crianças. => Cerca de dois terços dos votos, um terço delas crianças.
1 1/2 xícara => uma e meia xícara
Dia 1/2 de manhã e 25/12 => Dia 1/2 de manhã e 25/12
Palmeiras 3 x 0 Santos => Palmeiras 3 a 0 Santos
Flamengo 2x1 Vasco => Flamengo 2 a 1 Vasco
3 x 4 = 12 => 3 vezes 4 = 12
em 12x de R$ 108,33 sem juros => em 12 vezes de 108 reais e 33 centavos sem juros
2x por semana, em até 3x. => duas vezes por semana, em até 3 vezes.
tela de 1920x1080 => tela de 1920x1080
caixa de 10x20x30 cm e tração 4x4 => caixa de 10 por 20 por 30 centímetros e tração 4 por 4
O SUS, o PIX e o LED do MEC => O sus, o pix e o led do méqui
O § 1º do art. 3º e os §§ 1º e 2º. => O parágrafo 1º do artigo 3º e os parágrafos 1º e 2º.
no séc. XIX, cap. IV, vol. II => no século 19, capítulo 4, volume 2
R. das Flores, nº 45, ap. 32 => rua das Flores, número 45, apartamento 32
J. R. R. Tolkien, 45 anos => J. R. R. Tolkien, 45 anos
Veja a p. 45 e as pp. 10-15. => Veja a página 45 e as páginas 10 a 15.
Cresceu 1,2 p.p. => Cresceu 1,2 pontos percentuais.
um presente p/ você e café c/ leite s/ açúcar => um presente para você e café com leite sem açúcar
C# e somos #1 no #natal => C# e somos número 1 no natal
os anos 80 s e os anos 80s => os anos 80 s e os anos 80s
O aumento foi de 3 mil m² => O aumento foi de 3 mil metros quadrados
Sala 2, dia 1 e mesa 22 => Sala 2, dia 1 e mesa 22
as 200 maiores => as duzentas maiores
nas 24 horas => nas 24 horas
das 100 às 200 => das 100 às duzentas
De R$ 100-200, 10%-20% => De 100 reais a 200, 10 por cento a 20 por cento
Juros de 1% a.m. e 12% a.a. => Juros de 1 por cento ao mês e 12 por cento ao ano.
cubos de 2 cm x 2 cm => cubos de 2 centímetros por 2 centímetros
Por apenas 12x R$ 99,90. => Por apenas 12 vezes de 99 reais e 90 centavos.
Faça 3x12 repetições e traga 2 fotos 3x4. => Faça 3 por 12 repetições e traga duas fotos 3 por 4.
O fim da escala 6x1 e a escala 12x36 => O fim da escala 6 por 1 e a escala 12 por 36
Uma mesa de 2x1 metros. => Uma mesa de 2 por 1 metros.
5 x 3 é igual a 15. Quanto é 7x8? => 5 vezes 3 é igual a 15. Quanto é 7 vezes 8?
O jogo foi 2x1. => O jogo foi 2 a 1.
Leonardo da Vinci (1452-1519) => Leonardo da Vinci (1452 a 1519)
Tome 1x ao dia e pague em 1x. => Tome uma vez ao dia e pague em uma vez.
Moro no bloco 3H, turma 2H. => Moro no bloco 3H, turma 2H.
SÁBADO ÀS 20H => SÁBADO ÀS 20 horas
Os alunos do 3ºC foram ao museu. => Os alunos do 3ºC foram ao museu.
Maria V. Santos e João V. Lima. => Maria V. Santos e João V. Lima.
Dom João V. O rei morreu. => Dom João 5º. O rei morreu.
O cantor R. Kelly, 57 anos, foi preso. => O cantor R. Kelly, 57 anos, foi preso.
2 1/2 xícaras e 3 1/2 horas => duas e meia xícaras e 3 e meia horas
O carro 4x4 venceu o rali na quadra 3x3. => O carro 4 por 4 venceu o rali na quadra 3 por 3.
Século V. Roma caiu, e 1/3 dos 30 alunos sabia. => Século 5º. Roma caiu, e um terço dos 30 alunos sabia.
Tome de 2 em 2 horas, ou de 1 em 1 hora. => Tome de duas em duas horas, ou de uma em uma hora.
O pivô tem 2m05. => O pivô tem 2 metros e 05.
Consulta 1/3 das 9h às 11h. => Consulta 1/3 das 9 horas às 11 horas.
Leve ao forno a 200º por 1h => Leve ao forno a 200 graus por uma hora
Aberto das 8:00 – 18:00 => Aberto das 8 horas — 18 horas
"""


@pytest.mark.parametrize("frase", FRASES.strip().split("\n"))
def test_le_frases_do_dia_a_dia(frase):
    escrito, lido = frase.split(" => ")
    assert limpar(escrito, "pt-br") == lido


@pytest.mark.parametrize(
    "texto", ["É, eu sei.", "Ah, é?", "— É — disse ela.", "Eu... é... não", "É", "É 😀", "Ê, vida", "Ô, Maria!"]
)
def test_letra_sozinha_nao_e_lida_pelo_nome(texto):
    sons = fonemas(limpar(texto, "pt-br"), "pt-br")
    assert "aɡˈudʊ" not in sons and "flˈɛksʊ" not in sons  # "agudo" e "circunflexo"


@pytest.mark.parametrize("texto", ["Café é bom", "Isso é, sem dúvida", "A resposta é: sim", "Isso não é"])
def test_e_com_acento_na_frase_nao_muda(texto):
    assert limpar(texto, "pt-br") == texto


@pytest.mark.parametrize(
    ("escrito", "limpo"),
    [
        ("Bom dia😀tudo bem", "Bom dia tudo bem"),
        ("Olá 👍. Vamos", "Olá. Vamos"),
        ("⏰ Nota ⭐⭐⭐, clique ▶ e veja ⬇", "Nota, clique e veja"),
        ("arquivo_final_v2", "arquivo final v2"),
        ("**negrito**, _itálico_ e __forte__", "negrito, itálico e forte"),
        ("Leia em https://g1.globo.com/a. Depois conte.", "Leia em. Depois conte."),
        ("Olha: https://youtu.be/abc! Bom", "Olha: ! Bom"),
        ("Veja (https://a.b/c) e volte", "Veja () e volte"),
        ("Ela chegou – finalmente – em casa", "Ela chegou — finalmente — em casa"),
        ("Fase 2 - O retorno", "Fase 2 — O retorno"),
        ("- Um guarda-chuva", "Um guarda-chuva"),
    ],
)
def test_limpa_simbolos_em_todos_os_idiomas(escrito, limpo):
    assert limpar(escrito, "pt-br") == limpar(escrito, "es") == limpo


@pytest.mark.parametrize(
    ("idioma", "lido"),
    [("pt-br", "5 × 3 e 8 menos 3 = 5"), ("es", "5 por 3 e 8 menos 3 = 5"), ("en-us", "5 × 3 e 8 minus 3 = 5")],
)
def test_contas(idioma, lido):
    assert limpar("5 * 3 e 8 - 3 = 5", idioma) == lido


def test_acento_separado_e_letras_grudadas_do_pdf():
    texto = "A ação não é fácil às 5h, no final do fluxo"
    baguncado = unicodedata.normalize("NFD", texto).replace("final", "ﬁnal").replace("fluxo", "ﬂuxo")
    assert limpar(baguncado, "pt-br") == limpar(texto, "pt-br") == "A ação não é fácil às 5 horas, no final do fluxo"
    assert separar_trechos(unicodedata.normalize("NFD", texto))[0].texto == texto


def test_hindi_para_no_ponto_e_guarda_as_ligacoes():
    assert limpar("यह सस्ता है। मेरा नाम राज है।", "hi") == "यह सस्ता है. मेरा नाम राज है."
    assert limpar("क्\u200dया", "hi") == "क्\u200dया"


@pytest.mark.parametrize(
    ("escrito", "lido"),
    [
        ("$5 million", "5 million dollars"),
        ("$1", "1 dollar"),
        ("$1,200.50", "1200 dollars and 50 cents"),
        ("£3.01 or €2", "3 pounds and 1 penny or 2 euros"),
        ("US$ 2.5 billion", "2.5 billion dollars"),
        ("$5M and £5m", "5 million dollars and 5 million pounds"),
        ("$3.2bn, $5k", "3.2 billion dollars, 5 thousand dollars"),
        ("$5 Million, $100-million", "5 million dollars, 100 million dollars"),
        ("$5x and $55xy", "$5x and $55xy"),
    ],
)
def test_dinheiro_em_ingles(escrito, lido):
    assert limpar(escrito, "en-us") == limpar(escrito, "en-gb") == lido


@pytest.mark.parametrize(
    ("texto", "pausas"),
    [
        ("Oi. [pausa 1s] [pausa 1s] Tchau.", [1, 1, 0]),
        ("[pausa 10s] [pausa 10s]", [10, 10]),
        ("Um [pausa 500ms] dois [pausa 2 segundos] três [pausa 3 seg]", [0.5, 2, 3]),
        ("Um <break time='250ms'/> dois", [0.25, 0]),
        ("Oi. [pausa 2s] ***", [2]),
    ],
)
def test_pausas_somam_e_aceitam_outras_unidades(texto, pausas):
    assert [t.pausa for t in separar_trechos(texto)] == pausas


SILENCIOS = ["***", "___", "—", "...", "😀", "⭐⭐", "①", "[pausa 2s]", "https://a.b/c.", "", " \n "]


@pytest.mark.parametrize("texto", SILENCIOS)
def test_o_que_nao_se_fala(texto):
    assert not tem_fala(texto)
    assert not any(t.texto for t in separar_trechos(texto))


@pytest.mark.parametrize("texto", ["oi", "5", "é", "[pausa 1s] ah", "Veja https://a.b"])
def test_o_que_se_fala(texto):
    assert tem_fala(texto) and any(t.texto for t in separar_trechos(texto))


@pytest.mark.parametrize("link", ["https://a.b/?c=" + "natal2026-" * 40, "[aqui](https://a.b/?c=" + "natal2026-" * 40 + "x)"])
def test_link_comprido_nao_e_falado(link):
    texto = " ".join(t.texto for t in separar_trechos(f"Veja a oferta {link} e responda até sexta."))
    assert "natal" not in texto and texto.endswith("e responda até sexta.")


@pytest.mark.parametrize(
    "frase",
    [
        "The president of the United States visited St. Louis on Monday.",
        "We are going to meet at the main station at 10 a.m. on Monday morning.",
        "You should bring something warm to wear, e.g. a jacket or a sweater.",
        "Ieri sera in piazza abbiamo incontrato il sig. Rossi con la moglie.",
        "Quería preguntarle una cosa muy importante a Ud. antes de salir.",
        "कल शाम को हम सब लोग अस्पताल में जाकर डॉ. शर्मा से मिले थे।",
    ],
)
def test_abreviacao_de_outros_idiomas(frase):
    assert [t.texto for t in separar_trechos(frase)] == [frase]


def test_abreviacao_nao_termina_a_frase():
    texto = "De acordo com o que está previsto hoje no art. 5º da lei, a Srta. Helena citou J. R. R. Tolkien."
    assert [t.texto for t in separar_trechos(f"{texto} Fim.")] == [texto, "Fim."]


@pytest.mark.parametrize("texto", ["a gente foi andando pela rua " * 350, "um, dois; três: quatro " * 400, "x" * 5000])
def test_frase_sem_fim_sai_em_pedacos(texto):
    trechos = separar_trechos(texto)
    assert max(len(t.texto) for t in trechos) <= 300
    assert letras("".join(t.texto for t in trechos)) == letras(texto)
    assert {t.pausa for t in trechos[:-1]} == {0.1}


PROSA = (
    "A chuva começou logo depois do almoço e não parou mais até a noite, quando os moradores puderam sair. "
    "O prefeito João da Silva visitou o bairro com 25 funcionários, prometeu obras e foi embora de carro."
)


@pytest.mark.parametrize("largura", [50, 72, 80])
@pytest.mark.parametrize("quebra", ["\n", "\r\n", " \n"])
def test_desfaz_a_quebra_de_largura_fixa(largura, quebra):
    linhas = quebra.join(textwrap.wrap(PROSA, largura))
    junto = juntar_linhas(f"{linhas}{quebra}{quebra}{linhas}")
    assert junto == f"{PROSA}\n\n{PROSA}"


def test_junta_a_palavra_partida_no_fim_da_linha():
    assert juntar_linhas("Este livro conta a história do desenvol-\nvimento").endswith("história do desenvolvimento")
    assert juntar_linhas("Depois de tanto tempo longe de casa, diz-\nse feliz").endswith("casa, diz-se feliz")


@pytest.mark.parametrize(
    ("cima", "baixo", "junto"),
    [
        ("esco", "las", "escolas"), ("me", "nos", "menos"), ("no", "me", "nome"), ("mode", "lo", "modelo"),
        ("sema", "na", "semana"), ("meni", "nos", "meninos"), ("qua", "se", "quase"), ("par", "te", "parte"),
        ("aná", "lise", "análise"), ("hipóte", "se", "hipótese"), ("terça", "feira", "terça-feira"),
        ("recém", "nascido", "recém-nascido"), ("bem", "vindo", "bem-vindo"), ("fazê", "lo", "fazê-lo"),
        ("senti", "la", "senti-la"), ("fizeram", "no", "fizeram-no"), ("tornou", "se", "tornou-se"),
        ("chama", "se", "chama-se"), ("deu", "me", "deu-me"), ("avez", "vous", "avez-vous"), ("dit", "il", "dit-il"),
    ],
)  # fmt: skip
def test_hifen_no_fim_da_linha(cima, baixo, junto):
    comeco = "Uma linha comprida para ter quarenta letras"
    assert juntar_linhas(f"{comeco} {cima}-\n{baixo} e fim.") == f"{comeco} {junto} e fim."


@pytest.mark.parametrize(
    "paragrafo",
    [
        "A reunião foi marcada para o dia 25 de dezembro, às 14h30, na sede da\nAssembleia Legislativa.",
        "A empresa informou que a obra só será concluída no segundo semestre de\n2026, depois da licitação.",
        "Todos são iguais perante a lei, conforme estabelece o caput do art.\n5º da Constituição, e o Dr. João confirmou"
        " isso ao falar com o Sr.\nPedro ontem à noite na sede do tribunal, sem mais delongas nem etc.\ne assim ficou.",
        "\n".join(textwrap.wrap("प्रसिद्ध प्रोफेसर सोमवार की सुबह कक्षा में आए और उन्होंने छात्रों को बताया कि अब कुछ भी पहले जैसा नहीं रहेगा।", 60)),
    ],
    ids=["nome próprio", "número", "abreviação", "hindi"],
)
def test_desfaz_a_quebra_mesmo_sem_minuscula(paragrafo):
    assert juntar_linhas(paragrafo) == paragrafo.replace("\n", " ")


@pytest.mark.parametrize(
    "texto",
    [
        "leite\novos\npão",
        "Minha terra tem palmeiras,\nOnde canta o Sabiá;\nAs aves, que aqui gorjeiam,\nNão gorjeiam como lá.",
        "Não serei o cantor de uma mulher, de uma história,\nnão direi os suspiros ao anoitecer,\n"
        "não distribuirei entorpecentes ou cartas de suicida,\nnão fugirei para as ilhas",
        "— Você viu o que aconteceu ontem na praça da matriz\n— Não vi, conta logo o que foi que houve\n— Depois",
        "Como a inteligência artificial mudou o trabalho\nA chuva começou depois do almoço e não parou mais, disse.",
        "a) comprar o presente de aniversário da vovó\nb) levar o cachorro para tomar banho no pet shop",
        "Este é o primeiro parágrafo de um texto comum.\nEste é o segundo, que também tem uma frase inteira.",
        "Uma linha comprida sem ponto final que termina aqui\n[pausa 2s]\n***\noutra linha",
        "comprar o presente de aniversário da minha mãe no shopping\nlevar o carro na oficina para trocar o óleo e os pneus\n"
        "pagar a conta de luz antes que cortem a energia de casa\nligar para o dentista",
        "lavar a roupa da semana e passar as camisas\nligar para o Dr. Paulo e marcar o retorno\n"
        "responder os e-mails do pessoal do financeiro\ncomprar ração para o cachorro e para o gato",
        "eu caminho devagar pela rua sem ninguém\nenquanto a noite cai sobre as casas velhas.\n"
        "o vento leva as folhas para longe daqui\ne eu fico olhando o tempo que não volta.",
        "eu sei que vou te amar por toda a minha vida\nem cada despedida eu vou te amar\ndesesperadamente eu sei",
        "No meio do caminho tinha uma pedra\ntinha uma pedra no meio do caminho\ntinha uma pedra\n"
        "no meio do caminho tinha uma pedra.",
        "joão: você vai na festa da maria hoje à noite ou não vai?\npedro: vou sim, mas só depois da meia-noite, tá\njoão: beleza",
        "## O que você precisa saber sobre a enchente de ontem na cidade\nA chuva começou logo depois do almoço e não parou.",
        "Moradores do bairro reclamam da enchente que atingiu a cidade ontem\n"
        "A chuva começou logo depois do almoço e não parou mais até a noite, quando saíram.",
    ],
    ids=[
        "lista", "verso", "verso longo", "diálogo", "título", "itens", "parágrafos", "marcas", "tarefas", "com Dr.", "com pontos", "canção", "poema",
        "conversa", "título com #", "manchete",
    ],
)
def test_nao_junta_o_que_foi_quebrado_de_proposito(texto):
    assert juntar_linhas(texto) == texto


@pytest.mark.parametrize(
    ("texto", "blocos"),
    [
        ("", []),
        (" \n ", []),
        ("Um.\n\nDois.\nTrês.", ["Um.", "Dois.", "Três."]),
        ("Um.\n\n***\n\nDois.\n[pausa 2s]", ["Um.\n***", "Dois.\n[pausa 2s]"]),
        ("***\n[pausa 1s]\nUm.\nDois.", ["***\n[pausa 1s]\nUm.", "Dois."]),
        ("***", ["***"]),
        ("Primeira frase. Segunda frase. Terceira.", ["Primeira frase.", "Segunda frase.", "Terceira."]),
        ("umapalavramuitocompridamesmo assim", ["umapalavramuitocompr", "idamesmo assim"]),
        ("uma frase sem nenhum ponto no meio", ["uma frase sem nenhum", "ponto no meio"]),
    ],
)
def test_blocos_do_estudio(texto, blocos):
    assert em_blocos(texto, 20, 10) == blocos


def test_blocos_demais_se_juntam_sem_passar_do_tamanho():
    paragrafos = [f"Parágrafo {i}. " + "palavra " * (i % 7) for i in range(100)]
    blocos = em_blocos("\n\n".join(paragrafos), 500, 12)
    assert len(blocos) <= 12 and max(map(len, blocos)) <= 500
    assert letras("".join(blocos)) == letras("".join(paragrafos))
    assert len(em_blocos("\n".join(paragrafos), 100, 12)) <= 12  # não dá: a quantidade manda


@pytest.mark.parametrize("ruim", ["x", "!", "[", "1.111", "é ", "1-", "Sr. ", "***\n", "https://", "1° e ", "a\n", " ", "1", "123.", "[a](", "2 x ", "1/2 ", "5 km "])
def test_texto_estranho_nao_trava(ruim):
    inicio = time.perf_counter()
    texto = ruim * (20_000 // len(ruim))
    for trecho in separar_trechos(texto):
        limpar(trecho.texto, "pt-br")
    em_blocos(texto, 20_000, 100)
    tem_fala(texto)
    assert time.perf_counter() - inicio < 3


@pytest.mark.parametrize("pedaco", ["1", " ", "a ", "😀 ", "1,", "3x4 ", "º", "- "])
def test_texto_repetitivo_nao_trava_o_motor(pedaco):
    inicio = time.perf_counter()
    limpar((pedaco * 50_000)[:50_000], "pt-br")
    assert time.perf_counter() - inicio < 2
