import time

import numpy as np
import pytest

# As pastas são trocadas antes de qualquer teste: nada toca nas vozes e falas de verdade.
from super_voz import app as modulo_app
from super_voz import geracoes, vozes
from super_voz.config import TAXA


class KokoroFalsa:
    """Um apito com a duração do texto: testa tudo em volta sem carregar o modelo."""

    pronta, na_placa, erro, demora = True, False, "", 0.0

    def abrir(self):
        pass

    def falar(self, texto, voz, velocidade=1.0, idioma="pt-br"):
        time.sleep(self.demora)
        if "quebra" in texto:
            raise RuntimeError("a placa sumiu")
        return np.sin(np.arange(int(len(texto) / 16 / velocidade * TAXA)) * 0.05).astype(np.float32) * 0.5


@pytest.fixture
def pastas(tmp_path, monkeypatch):
    monkeypatch.setattr(vozes, "VOZES", tmp_path / "vozes")
    monkeypatch.setattr(geracoes, "DADOS", tmp_path / "dados")
    monkeypatch.setattr(modulo_app, "DADOS", tmp_path / "dados")
    return tmp_path


@pytest.fixture
def kokoro():
    return KokoroFalsa()


@pytest.fixture
def cliente(pastas, kokoro):
    from fastapi.testclient import TestClient

    with TestClient(modulo_app.criar_app(kokoro), base_url="http://127.0.0.1:8880") as c:
        yield c


@pytest.fixture
def gerar(cliente):
    def pedir(texto="Bom dia, tudo bem?", **resto) -> dict:
        fala = cliente.post("/geracoes", json={"texto": texto, **resto}).json()
        for _ in range(200):
            fala = cliente.get(f"/geracoes/{fala['id']}").json()
            if fala["estado"] != "gerando":
                return fala
            time.sleep(0.02)
        raise AssertionError("a fala não terminou")

    return pedir
