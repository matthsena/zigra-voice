"""As vozes: as 54 da Kokoro, as clonadas e as misturas.

Uma voz é uma matriz 510 x 1 x 256. Por isso dá para misturar duas somando os números, e
para desenhar cada uma: a `assinatura` são as direções em que as vozes mais diferem.
"""

import json
import logging
import re
import tempfile
import threading
import unicodedata
import wave
from itertools import chain, groupby
from pathlib import Path

import numpy as np

from .config import VOZES, arquivo_modelo, pasta_privada

TAXA_DA_GRAVACAO = 44_100
MINIMO, MAXIMO = 5, 60  # segundos de gravação para clonar
MUDO = 0.001  # volume
PADRAO = "pf_dora*0.5 + af_heart*0.5"

ORIGENS = {
    "a": "Inglês (EUA)", "b": "Inglês (Reino Unido)", "e": "Espanhol", "f": "Francês", "h": "Hindi",
    "i": "Italiano", "j": "Japonês", "p": "Português", "z": "Chinês",
}  # fmt: skip
# Notas dos autores da Kokoro (VOICES.md), de A a F. Espanhol e português não têm nota.
NOTAS = {
    "af_heart": "A", "af_alloy": "C", "af_aoede": "C+", "af_bella": "A-", "af_jessica": "D", "af_kore": "C+",
    "af_nicole": "B-", "af_nova": "C", "af_river": "D", "af_sarah": "C+", "af_sky": "C-", "am_adam": "F+",
    "am_echo": "D", "am_eric": "D", "am_fenrir": "C+", "am_liam": "D", "am_michael": "C+", "am_onyx": "D",
    "am_puck": "C+", "am_santa": "D-", "bf_alice": "D", "bf_emma": "B-", "bf_isabella": "C", "bf_lily": "D",
    "bm_daniel": "D", "bm_fable": "C", "bm_george": "C", "bm_lewis": "D+", "jf_alpha": "C+",
    "jf_gongitsune": "C", "jf_nezumi": "C-", "jf_tebukuro": "C", "jm_kumo": "C-", "zf_xiaobei": "D",
    "zf_xiaoni": "D", "zf_xiaoxiao": "D", "zf_xiaoyi": "D", "zm_yunjian": "D", "zm_yunxi": "D",
    "zm_yunxia": "D", "zm_yunyang": "D", "ff_siwis": "B-", "hf_alpha": "C", "hf_beta": "C", "hm_omega": "C",
    "hm_psi": "C", "if_sara": "C", "im_nicola": "C",
}  # fmt: skip


class VozInvalida(ValueError):
    pass


class Vozes:
    def __init__(self):
        self._trava = threading.Lock()  # duas vozes novas com o mesmo nome: só a primeira fica
        with np.load(arquivo_modelo("voices-v1.0.bin")) as arquivo:
            self._prontas = {nome: arquivo[nome].astype(np.float32) for nome in arquivo.files}
        medias = np.stack([self._media(v) for v in self._prontas.values()])
        self._centro = medias.mean(0)
        _, forcas, direcoes = np.linalg.svd(medias - self._centro, full_matrices=False)
        self._direcoes = direcoes[:24] * (np.sqrt(len(medias)) / forcas[:24, None])

    @staticmethod
    def _media(voz: np.ndarray) -> np.ndarray:
        return voz.reshape(-1, 256).mean(0)

    def assinatura(self, voz: np.ndarray) -> list[float]:
        """24 números, linear: a assinatura de uma mistura é a mistura das assinaturas."""
        return [round(float(n), 3) for n in self._direcoes @ (self._media(voz) - self._centro)]

    def minhas(self) -> list[str]:
        return sorted((p.stem for p in VOZES.glob("*.npy")), key=str.casefold)

    def _uma(self, nome: str) -> np.ndarray:
        if nome in self._prontas:
            return self._prontas[nome]
        if nome in self.minhas():
            try:
                voz = np.load(VOZES / f"{nome}.npy", allow_pickle=False)
            except (ValueError, OSError, EOFError):
                voz = None
            if voz is None or voz.shape != (510, 1, 256):
                raise VozInvalida(f'O arquivo da voz "{nome}" está estragado.')
            return voz
        raise VozInvalida(f'Não existe a voz "{nome}".')

    def achar(self, voz: str) -> np.ndarray:
        """Aceita um nome ("pf_dora", "Leonor") ou uma mistura ("pf_dora*0.7 + af_heart*0.3")."""
        soma, total = 0, 0.0
        for parte in voz.split("+"):
            nome, _, peso = (p.strip() for p in parte.partition("*"))
            try:
                peso = float(peso or 1)
            except ValueError:
                raise VozInvalida(f'Não entendi o peso em "{parte.strip()}".') from None
            if not 0 < peso <= 100:
                raise VozInvalida("O peso de cada voz precisa ser maior que zero.")
            soma, total = soma + self._uma(nome) * peso, total + peso
        return (soma / total).astype(np.float32)

    def nome(self, voz: str) -> str:
        """Como a voz aparece na tela."""
        partes = [p.partition("*")[0].strip() for p in voz.split("+")]
        return " + ".join(p.partition("_")[2].capitalize() if p in self._prontas else p for p in partes)

    def criada(self, voz: str) -> float:
        """A data do arquivo da voz; numa mistura escrita, a da parte mais nova. As prontas não têm: 0."""
        partes = {p.partition("*")[0].strip() for p in voz.split("+")}
        return max((p.stat().st_mtime for p in VOZES.glob("*.npy") if p.stem in partes), default=0.0)

    def ficha(self, voz: str) -> dict:
        ficha = {
            "id": voz, "nome": self.nome(voz), "tipo": "pronta", "origem": None, "genero": None,
            "nota": None, "partes": None, "tem_gravacao": False, "criada": self.criada(voz),
            "assinatura": self.assinatura(self.achar(voz)),
        }  # fmt: skip
        if voz in self._prontas:
            ficha |= {
                "origem": ORIGENS[voz[0]],
                "genero": "feminina" if voz[1] == "f" else "masculina",
                "nota": NOTAS.get(voz),
            }
        elif voz != PADRAO:
            receita = VOZES / f"{voz}.json"
            partes = json.loads(receita.read_text())["partes"] if receita.exists() else None
            ficha |= {
                "tipo": "mistura" if partes else "clonada",
                "partes": partes,
                "tem_gravacao": (VOZES / f"{voz}.wav").exists(),
            }
        else:
            ficha["partes"] = [{"voz": "pf_dora", "peso": 0.5}, {"voz": "af_heart", "peso": 0.5}]
        return ficha

    def lista(self) -> list[dict]:
        # Português primeiro; depois, as mais bem avaliadas.
        ordem = sorted(self._prontas, key=lambda v: (v[0] != "p", self._ordem_da_nota(v), v))
        fichas = []
        for voz in (PADRAO, *self.minhas(), *ordem):
            try:
                fichas.append(self.ficha(voz))
            except (ValueError, OSError, EOFError, KeyError) as erro:  # um arquivo ruim não esconde as outras
                logging.getLogger("uvicorn.error").warning("A voz %r ficou fora da lista: %s", voz, erro)
        return fichas

    @staticmethod
    def _ordem_da_nota(voz: str) -> tuple:
        nota = NOTAS.get(voz, "C")
        return nota[0], {"+": 0, "": 1, "-": 2}[nota[1:]]

    def _nome_novo(self, nome: str) -> str:
        # Sem "_", "*" e "+", o nome nunca se confunde com uma voz da Kokoro nem com uma mistura.
        # Os sinais (Mn e Mc) são as vogais do hindi.
        nome = "".join(
            c if c.isalnum() or c == "-" or unicodedata.category(c) in ("Mn", "Mc") else " " * c.isspace()
            for c in unicodedata.normalize("NFC", nome)
        )
        nome = " ".join(nome.split())[:40].strip()
        if not any(c.isalnum() for c in nome):
            raise VozInvalida("Dê um nome para a voz, com letras ou números.")
        self._conferir_livre(nome)
        return nome

    def _conferir_livre(self, nome: str) -> None:
        if nome.casefold() in (v.casefold() for v in (*self._prontas, *self.minhas())):
            raise VozInvalida(f'Já existe uma voz chamada "{nome}".')

    def _guardar(self, nome: str, preparar) -> None:
        """`preparar(pasta)` escreve os arquivos; eles só aparecem na lista quando estão completos."""
        destino = pasta_privada(VOZES)
        with tempfile.TemporaryDirectory(dir=destino) as pasta:
            preparar(Path(pasta))
            with self._trava:
                self._conferir_livre(nome)
                # O .npy vai por último: é ele que faz a voz existir.
                for pronto in sorted(Path(pasta).iterdir(), key=lambda p: p.suffix == ".npy"):
                    pronto.chmod(0o600)
                    pronto.rename(destino / (nome + pronto.suffix))

    def misturar(self, nome: str, partes: list[dict]) -> dict:
        nome = self._nome_novo(nome)
        voz = self.achar(" + ".join(f"{p['voz']}*{p['peso']}" for p in partes))

        def preparar(pasta: Path) -> None:
            np.save(pasta / "voz.npy", voz)
            (pasta / "voz.json").write_text(json.dumps({"partes": partes}, ensure_ascii=False))

        self._guardar(nome, preparar)
        return self.ficha(nome)

    def clonar(self, nome: str, audio: Path) -> dict:
        nome = self._nome_novo(nome)
        try:
            som = ler_audio(audio)
        except Exception:
            raise VozInvalida("Não consegui ler esse áudio. Tente um arquivo MP3, WAV ou M4A.") from None
        som, fala = sem_silencio_no_comeco(som)
        if not fala:
            raise VozInvalida("A gravação está quase muda. Confira o microfone.")
        # O mp3 e o webm comem alguns milésimos; e quem fala respira, então metade do tempo já serve.
        segundos = len(som) / TAXA_DA_GRAVACAO
        if segundos < MINIMO - 0.05 or fala < MINIMO / 2:
            tem = f"{min(segundos, fala if fala < MINIMO / 2 else segundos):.1f}".replace(".", ",")
            raise VozInvalida(f"A gravação tem {tem} s de fala; preciso de pelo menos {MINIMO}.")
        som = som / max(1, np.abs(som).max())  # de estéreo para mono, o som pode passar do teto
        voz = criar_clone(som)

        def preparar(pasta: Path) -> None:
            np.save(pasta / "voz.npy", voz)
            with wave.open(str(pasta / "voz.wav"), "wb") as w:
                w.setnchannels(1), w.setsampwidth(2), w.setframerate(TAXA_DA_GRAVACAO)
                w.writeframes((np.clip(som, -1, 1) * 32767).astype("<i2").tobytes())

        self._guardar(nome, preparar)
        return self.ficha(nome)

    def gravacao(self, voz: str) -> Path:
        caminho = VOZES / f"{voz}.wav"
        if voz not in self.minhas() or not caminho.exists():
            raise VozInvalida("Essa voz não tem gravação original.")
        return caminho

    def apagar(self, voz: str) -> None:
        if voz not in self.minhas():
            raise VozInvalida("Só dá para apagar as vozes que você criou.")
        for final in (".npy", ".wav", ".json"):
            (VOZES / f"{voz}{final}").unlink(missing_ok=True)


def ler_audio(caminho: Path) -> np.ndarray:
    """Um minuto de qualquer arquivo de áudio ou vídeo, em mono, a partir do primeiro som."""
    import av

    def quadros(entrada):
        for pacote in entrada.demux(audio=0):
            try:
                yield from pacote.decode()
            except av.error.InvalidDataError:
                continue  # um pedaço estragado não derruba o resto

    def pedacos(entrada):
        # Um MP3 emendado muda de formato no meio, e cada formato precisa do seu conversor.
        for _, iguais in groupby(quadros(entrada), lambda q: (q.format.name, q.layout.name, q.sample_rate)):
            conversor = av.AudioResampler("flt", "mono", TAXA_DA_GRAVACAO)
            for quadro in chain(iguais, [None]):  # None: o fim, que ficou no conversor
                for pedaco in conversor.resample(quadro):
                    yield pedaco.to_ndarray().reshape(-1)

    partes, total = [], 0
    with av.open(str(caminho)) as entrada:
        for pedaco in pedacos(entrada):
            if not partes and np.sqrt(np.mean(pedaco**2)) < MUDO:
                continue
            partes.append(pedaco)
            total += len(pedaco)
            if total >= MAXIMO * TAXA_DA_GRAVACAO:
                break
    return np.concatenate([np.zeros(0, np.float32), *partes])[: MAXIMO * TAXA_DA_GRAVACAO]


def sem_silencio_no_comeco(som: np.ndarray) -> tuple[np.ndarray, float]:
    """O som a partir da fala, porque o clone só ouve os primeiros 30 s, e quantos segundos ele tem de fala."""
    janela = TAXA_DA_GRAVACAO // 10
    volumes = np.array([np.sqrt(np.mean(som[i : i + janela] ** 2)) for i in range(0, len(som), janela)])
    # Comparado com o volume comum, e não com o maior: uma batida no microfone não apaga a fala.
    altos = np.flatnonzero(volumes >= max(MUDO, 0.05 * np.percentile(volumes, 90))) if len(volumes) else volumes
    return (som[max(0, int(altos[0]) - 1) * janela :], len(altos) / 10) if len(altos) else (som, 0.0)


def criar_clone(som: np.ndarray) -> np.ndarray:
    """O inno-kokoro cria uma voz no formato da Kokoro a partir dos primeiros 30 s."""
    from inno_kokoro.enroll import Tuner, enroll

    pesos = arquivo_modelo("inno-kokoro/model.safetensors")
    voz, _ = enroll(som, TAXA_DA_GRAVACAO, Tuner(str(pesos), backend="onnx", check_update=False))
    if not np.isfinite(voz).all():
        raise VozInvalida("A voz criada saiu com defeito; tente outra gravação.")
    return voz
