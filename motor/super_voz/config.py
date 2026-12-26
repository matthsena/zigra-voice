"""Onde ficam os modelos, as vozes e os dados. Tudo no computador do usuário."""

import os
from pathlib import Path


def _pasta(variavel: str, padrao: str) -> Path:
    return Path(os.environ.get(variavel) or padrao).expanduser()


# Os modelos e as vozes são os mesmos do super-fone: o que se cria num aparece no outro.
MODELOS = _pasta("SUPER_VOZ_MODELOS", "~/.cache/super-fone")
VOZES = _pasta("SUPER_VOZ_VOZES", "~/.local/share/super-fone/vozes/kokoro")
DADOS = _pasta("SUPER_VOZ_DADOS", "~/.local/share/super-voz")
PORTA = int(os.environ.get("SUPER_VOZ_PORTA") or 8880)

TAXA = 24_000  # amostras por segundo que a Kokoro produz
MAXIMO_DE_LETRAS = 50_000  # por geração: perto de uma hora de fala
MAXIMO_DE_BLOCOS = 2_000  # quantos um projeto novo pode ter; textos maiores juntam parágrafos vizinhos

IDIOMAS = {
    "pt-br": "Português",
    "en-us": "Inglês (EUA)",
    "en-gb": "Inglês (Reino Unido)",
    "es": "Espanhol",
    "fr-fr": "Francês",
    "it": "Italiano",
    "hi": "Hindi",
}


def arquivo_modelo(nome: str) -> Path:
    caminho = MODELOS / nome
    if not caminho.exists():
        raise RuntimeError(f"Falta o modelo {caminho}. Rode ./baixar_modelos.sh")
    return caminho


def pasta_privada(caminho: Path) -> Path:
    """Textos, falas e vozes são pessoais: só o dono da conta lê."""
    caminho.mkdir(parents=True, exist_ok=True, mode=0o700)
    return caminho
