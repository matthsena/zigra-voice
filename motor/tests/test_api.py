import io
import threading
import time
import wave

import pytest

from super_voz import geracoes
from super_voz.app import criar_app
from super_voz.banco import Banco
from super_voz.config import TAXA


def segundos(wav: bytes) -> float:
    with wave.open(io.BytesIO(wav)) as w:
        assert (w.getnchannels(), w.getframerate()) == (1, TAXA)
        return w.getnframes() / TAXA


def test_gerar_ouvir_e_baixar(cliente, gerar):
    fala = gerar("Bom dia! " * 30)
    assert fala["estado"] == "pronta" and len(fala["picos"]) == 160
    wav = cliente.get(f"/geracoes/{fala['id']}/audio")
    assert segundos(wav.content) == pytest.approx(fala["duracao"], abs=0.02)
    assert cliente.get(f"/geracoes/{fala['id']}/audio", headers={"Range": "bytes=0-9"}).status_code == 206
    mp3 = cliente.get(f"/geracoes/{fala['id']}/audio?formato=mp3&anexo=true")
    assert mp3.content[:1] == b"\xff" and "attachment" in mp3.headers["content-disposition"]


def test_ao_vivo_entrega_a_fala_inteira(cliente, kokoro, gerar):
    kokoro.demora = 0.05
    fala = cliente.post("/geracoes", json={"texto": "Uma frase de tamanho médio para falar. " * 20}).json()
    assert fala["estado"] == "gerando"
    ao_vivo = cliente.get(f"/geracoes/{fala['id']}/ao-vivo").content
    depois = cliente.get(f"/geracoes/{fala['id']}/audio?formato=mp3").content
    assert ao_vivo == depois


def test_cancelar_no_meio_nao_deixa_restos(cliente, kokoro):
    kokoro.demora = 0.1
    fala = cliente.post("/geracoes", json={"texto": "Uma frase de tamanho médio para falar. " * 60}).json()
    time.sleep(0.25)
    assert cliente.delete(f"/geracoes/{fala['id']}").status_code == 204
    time.sleep(0.4)
    assert cliente.get(f"/geracoes/{fala['id']}").status_code == 404
    assert not list((geracoes.DADOS / "falas").iterdir())


def test_ouvir_uma_fala_apagada_antes_do_primeiro_som(cliente, kokoro):
    kokoro.demora = 0.3
    fala = cliente.post("/geracoes", json={"texto": "Uma frase."}).json()
    apagar = threading.Timer(0.1, cliente.delete, [f"/geracoes/{fala['id']}"])
    apagar.start()
    assert cliente.get(f"/geracoes/{fala['id']}/ao-vivo").content == b""
    apagar.join()


def test_erro_da_kokoro_chega_na_tela(cliente, gerar):
    fala = gerar("isto quebra tudo")
    assert fala["estado"] == "erro" and "placa sumiu" in fala["erro"]
    assert cliente.get("/geracoes").json() == []


@pytest.mark.parametrize(
    "pedido", [{"texto": ""}, {"texto": "..."}, {"texto": "oi", "voz": "ninguem"}, {"texto": "oi", "velocidade": 9}, {"texto": "oi", "idioma": "xx"}]
)
def test_pedido_ruim_explica_o_motivo(cliente, pedido):
    resposta = cliente.post("/geracoes", json=pedido)
    assert resposta.status_code in (400, 422) and isinstance(resposta.json()["detail"], str)


def test_historico_busca_e_pagina(cliente, gerar):
    for texto in ("um gato", "dois gatos", "100% cachorro"):
        gerar(texto)
    todas = cliente.get("/geracoes").json()
    assert [f["texto"] for f in todas] == ["100% cachorro", "dois gatos", "um gato"]
    assert len(cliente.get("/geracoes?busca=gato").json()) == 2
    assert [f["texto"] for f in cliente.get("/geracoes?busca=0%25").json()] == ["100% cachorro"]
    assert [f["texto"] for f in cliente.get(f"/geracoes?antes={todas[0]['criada']}&limite=1").json()] == ["dois gatos"]


def test_busca_ignora_acentos_e_maiusculas(cliente, gerar):
    gerar("Água limpa")
    for busca in ("água", "AGUA", "Água", "limpa"):
        assert len(cliente.get("/geracoes", params={"busca": busca}).json()) == 1
    assert cliente.get("/totais").json()["falas"] == 1


def test_amostra_da_mistura_deixa_pular(cliente):
    pedido = {"voz": "pf_dora*0.300 + pm_alex*0.700"}
    primeira = cliente.get("/vozes/amostra", params=pedido)
    assert int(primeira.headers["content-length"]) == len(primeira.content)
    assert cliente.get("/vozes/amostra", params=pedido, headers={"Range": "bytes=5-9"}).status_code == 206
    assert primeira.headers["cache-control"] == "no-cache"


def test_outros_sites_e_outros_enderecos_sao_recusados(cliente):
    assert cliente.get("/vozes", headers={"Origin": "https://mal.example"}).status_code == 403
    assert cliente.get("/vozes", headers={"Origin": "null"}).status_code == 403
    assert cliente.get("/vozes", headers={"Host": "mal.example"}).status_code == 400
    assert cliente.get("/vozes", headers={"Origin": "http://localhost:3000"}).status_code == 200


def test_clonar_exige_autorizacao(cliente):
    resposta = cliente.post("/vozes/clonar", data={"nome": "Ana"}, files={"audio": b"x"})
    assert resposta.status_code == 400 and "autorização" in resposta.json()["detail"]
    resposta = cliente.post("/vozes/clonar", data={"nome": "Ana", "autorizado": "true"}, files={"audio": b"isto nao e audio"})
    assert resposta.status_code == 400 and "ler esse áudio" in resposta.json()["detail"]


@pytest.fixture
def projeto(cliente):
    """Cria um projeto e devolve um ajudante para mexer nele."""

    class Projeto:
        def __init__(self, texto: str, **resto):
            resposta = cliente.post("/projetos", json={"titulo": "Conto", "texto": texto, **resto})
            assert resposta.status_code == 201, resposta.text
            self.dados = resposta.json()
            self.endereco = f"/projetos/{self.dados['id']}"

        @property
        def blocos(self) -> list[dict]:
            return self.dados["blocos"]

        def salvar(self, **resto):
            corpo = {c: self.dados[c] for c in ("titulo", "idioma", "blocos")} | resto
            return cliente.put(self.endereco, json=corpo)

        def gerar(self, blocos: list[str] | None = None) -> dict:
            feito = cliente.post(f"{self.endereco}/gerar", json={"blocos": blocos}).json()
            for _ in range(300):
                self.dados = cliente.get(self.endereco).json()
                if all(f["estado"] != "gerando" for f in self.dados["falas"].values()):
                    return feito
                time.sleep(0.02)
            raise AssertionError("os blocos não terminaram")

        def exportar(self, formato="wav"):
            return cliente.get(f"{self.endereco}/audio?formato={formato}")

    return Projeto


def test_projeto_do_texto_ao_arquivo(cliente, projeto):
    conto = projeto("Primeiro.\n\nSegundo.")
    assert [b["texto"] for b in conto.blocos] == ["Primeiro.", "Segundo."]
    assert conto.exportar().status_code == 409

    assert len(conto.gerar()["falas"]) == 2
    esperado = sum(f["duracao"] for f in conto.dados["falas"].values()) + 0.6
    assert segundos(conto.exportar().content) == pytest.approx(esperado, abs=0.03)
    assert cliente.get("/projetos").json()[0]["blocos"] == 2
    assert conto.gerar()["falas"] == {}  # nada mudou, nada a fazer

    conto.blocos[0]["texto"] = "Mudei."  # o áudio ficou velho
    assert conto.salvar().status_code == 200
    assert conto.exportar().status_code == 409
    assert len(conto.gerar()["falas"]) == 1 and conto.exportar().status_code == 200

    assert cliente.delete(conto.endereco).status_code == 204
    assert not any((geracoes.DADOS / "falas" / f"{b['geracao']}.wav").exists() for b in conto.blocos)


def test_bloco_sem_fala_nao_trava_o_projeto(projeto):
    conto = projeto("Um.\n\nDois.\n\nTrês.")
    for bloco, texto in zip(conto.blocos, ("***", "[pausa 2s]", "https://exemplo.com")):
        bloco["texto"] = texto
    conto.blocos.append({"id": "novo", "texto": "Fim.", "voz": "pf_dora", "velocidade": 1})
    conto.salvar()
    conto.gerar()
    duracoes = [conto.dados["falas"][b["geracao"]]["duracao"] for b in conto.blocos]
    assert duracoes[1] == pytest.approx(2) and duracoes[0] == duracoes[2] == pytest.approx(0.3)
    assert conto.exportar("mp3").status_code == 200


def test_voz_apagada_nao_impede_os_outros_blocos(projeto):
    conto = projeto("Um.\n\nDois.\n\nTrês.")
    conto.blocos[1]["voz"] = "Rui"
    conto.salvar()
    assert "Rui" in conto.gerar()["problema"]
    assert [bool(b["geracao"]) for b in conto.blocos] == [True, False, True]


def test_salvamento_atrasado_nao_perde_o_audio(projeto):
    conto = projeto("Um.\n\nDois.")
    antigos = [dict(b) for b in conto.blocos]
    conto.gerar()
    assert conto.salvar(blocos=antigos).status_code == 200
    assert conto.exportar().status_code == 200


def test_duas_abas_nao_se_apagam(cliente, projeto):
    conto = projeto("Um.")
    aberto_nas_duas = conto.dados["mudado"]
    novo = conto.salvar(titulo="Da primeira aba", mudado=aberto_nas_duas).json()["mudado"]
    recusado = conto.salvar(titulo="Da segunda aba", mudado=aberto_nas_duas)
    assert recusado.status_code == 409 and "outra aba" in recusado.json()["detail"]
    assert conto.salvar(titulo="Da primeira, de novo", mudado=novo).status_code == 200
    assert cliente.get(conto.endereco).json()["titulo"] == "Da primeira, de novo"


def test_gerar_numa_aba_velha_avisa(cliente, projeto):
    conto = projeto("Um.\n\nDois.")
    antes = conto.dados["mudado"]
    conto.salvar(titulo="Da outra aba", mudado=antes)
    recusado = cliente.post(f"{conto.endereco}/gerar", json={"mudado": antes})
    assert recusado.status_code == 409 and not any(b["geracao"] for b in cliente.get(conto.endereco).json()["blocos"])


def test_salvamento_repetido_nao_e_conflito(projeto):
    conto = projeto("Um.")
    antes = conto.dados["mudado"]
    assert conto.salvar(titulo="Novo", mudado=antes).status_code == 200
    assert conto.salvar(titulo="Novo", mudado=antes).status_code == 200  # a primeira resposta se perdeu


def test_salvar_por_cima_conta_que_audios_ficaram(cliente, projeto):
    conto = projeto("Um.\n\nDois.")
    conto.gerar()
    dados = cliente.get(conto.endereco).json()
    um, dois = dados["blocos"]
    conto.salvar(blocos=[um])  # a outra aba apagou o segundo
    volta = conto.salvar(blocos=[um, dois]).json()
    assert volta["geracoes"] == {um["id"]: um["geracao"], dois["id"]: None} and list(volta["falas"]) == [um["geracao"]]


def test_arquivo_de_voz_estragado_nao_impede_os_outros_blocos(cliente, projeto, pastas):
    conto = projeto("Um.\n\nDois.")
    cliente.post("/vozes/misturar", json={"nome": "Bia", "partes": [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}]})
    um, dois = cliente.get(conto.endereco).json()["blocos"]
    conto.salvar(blocos=[um, dois | {"voz": "Bia"}])
    (pastas / "vozes" / "Bia.npy").write_bytes(b"xx")
    feito = cliente.post(f"{conto.endereco}/gerar", json={}).json()
    assert list(feito["geracoes"]) == [um["id"]] and "estragado" in feito["problema"]
    openai = cliente.post("/v1/audio/speech", json={"input": "Oi", "voice": "Bia"})
    assert openai.status_code == 400 and "estragado" in openai.json()["error"]["message"]


def test_disco_cheio_nao_prende_o_bloco(cliente, projeto, monkeypatch):
    conto = projeto("Um.")
    salvar = Banco.salvar

    def cheio(banco, tabela, *linhas):
        if tabela == "geracoes" and linhas[0]["estado"] != "gerando":
            raise OSError("disco cheio")
        salvar(banco, tabela, *linhas)

    monkeypatch.setattr(Banco, "salvar", cheio)
    cliente.post(f"{conto.endereco}/gerar", json={})
    for _ in range(100):
        fala = next(iter(cliente.get(conto.endereco).json()["falas"].values()))
        if fala["estado"] != "gerando":
            break
        time.sleep(0.02)
    assert fala["estado"] == "pronta" and conto.exportar().status_code == 200


def test_apagar_um_livro_nao_segura_os_outros_projetos(cliente, projeto):
    livro, outro = projeto("\n\n".join(f"Bloco {i}." for i in range(600))), projeto("Um.")
    cliente.post(f"{livro.endereco}/gerar", json={})
    inicio = time.perf_counter()
    assert cliente.delete(livro.endereco).status_code == 204
    assert outro.salvar(titulo="Novo").status_code == 200
    assert time.perf_counter() - inicio < 1.5


def test_voz_refeita_com_o_mesmo_nome_pede_audio_novo(cliente, projeto):
    def misturar(peso):
        partes = [{"voz": "pf_dora", "peso": peso}, {"voz": "pm_alex", "peso": 1 - peso}]
        return cliente.post("/vozes/misturar", json={"nome": "Bia", "partes": partes}).json()

    misturar(0.5)
    conto = projeto("Um.", voz="Bia")
    conto.gerar()
    assert conto.exportar().status_code == 200
    cliente.delete("/vozes?voz=Bia")
    assert conto.exportar().status_code == 200  # o áudio já feito continua valendo
    time.sleep(0.02)
    misturar(0.3)
    assert conto.exportar().status_code == 409
    assert len(conto.gerar()["falas"]) == 1


def test_livro_grande_entra_inteiro(projeto):
    livro = projeto("\n\n".join(f"Parágrafo {n}." for n in range(5000)))
    palavras = " ".join(b["texto"] for b in livro.blocos).split()
    assert len(livro.blocos) <= 2000 and palavras[-1] == "4999." and len(palavras) == 10_000
    sem_quebra = projeto("uma palavra depois da outra " * 4000)  # 112 mil letras sem ponto nem linha
    assert len(sem_quebra.blocos) == 3


def test_frase_curta_nao_espera_o_livro(cliente, projeto, kokoro, gerar):
    kokoro.demora = 0.1
    livro = projeto("\n\n".join(f"Parágrafo {n}." for n in range(200)))
    cliente.post(f"{livro.endereco}/gerar", json={})
    inicio = time.perf_counter()
    assert gerar("Oi.")["estado"] == "pronta" and time.perf_counter() - inicio < 1
    cliente.delete(livro.endereco)  # apagar o projeto esvazia a fila
    time.sleep(0.3)
    assert len(list((geracoes.DADOS / "falas").iterdir())) == 1


def test_motivo_da_recusa_em_portugues(cliente):
    resposta = cliente.post("/projetos", json={"texto": "a" * 1_000_001})
    assert resposta.json()["detail"] == "O campo texto passa do limite de 1000000 letras."


def test_ao_religar_descarta_o_que_ficou_pela_metade(cliente, gerar, kokoro):
    pronta = gerar("fica")
    kokoro.demora = 1
    presa = cliente.post("/geracoes", json={"texto": "não terminou"}).json()
    rotas = {r.path for r in criar_app(kokoro).routes}  # outro motor, na mesma pasta
    assert "/geracoes" in rotas
    from super_voz.banco import Banco

    banco = Banco(geracoes.DADOS / "super-voz.db")
    assert banco.achar("geracoes", pronta["id"]) and not banco.achar("geracoes", presa["id"])
    cliente.delete(f"/geracoes/{presa['id']}")


@pytest.mark.parametrize(("formato", "tipo"), [("mp3", "audio/mpeg"), ("wav", "audio/wav"), ("pcm", "audio/pcm")])
def test_formato_da_openai(cliente, formato, tipo):
    pedido = {"model": "tts-1", "input": "Olá, mundo.", "voice": "pf_dora", "response_format": formato}
    resposta = cliente.post("/v1/audio/speech", json=pedido)
    assert resposta.status_code == 200 and resposta.headers["content-type"] == tipo and len(resposta.content) > 1000


def test_falha_do_motor_no_formato_da_openai(cliente):
    resposta = cliente.post("/v1/audio/speech", json={"input": "isto quebra tudo"})
    assert resposta.status_code == 500 and resposta.json()["error"] == {"message": "a placa sumiu", "type": "server_error"}


def test_erro_no_formato_da_openai(cliente):
    resposta = cliente.post("/v1/audio/speech", json={"input": "oi", "voice": "ninguem"})
    assert resposta.status_code == 400 and "ninguem" in resposta.json()["error"]["message"]
