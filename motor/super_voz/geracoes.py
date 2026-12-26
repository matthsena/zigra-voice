"""Gera as falas em segundo plano. Dá para ouvir enquanto a fala ainda está sendo criada."""

import threading
import time
import uuid
import wave
from collections.abc import Iterable, Iterator
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import lameenc
import numpy as np

from .banco import Banco
from .config import DADOS, TAXA, pasta_privada
from .kokoro import Kokoro, silencio
from .texto import separar_trechos
from .vozes import Vozes

CABECALHO = 44  # bytes antes do som num arquivo .wav
BLOCO = TAXA // 20  # um pico de volume a cada 50 ms
PICOS = 160  # quantas barras a onda tem na tela
SEM_FALA = 0.3  # segundos de silêncio de um bloco do Estúdio que só tem "***"
UM_DIA = 86_400


class Geradora:
    def __init__(self, banco: Banco, kokoro: Kokoro, vozes: Vozes):
        self.banco, self._kokoro, self._vozes = banco, kokoro, vozes
        self._pasta = pasta_privada(DADOS / "falas")
        self._abertas: dict[str, "_Aberta"] = {}
        # Uma fila para cada lugar: uma frase curta não espera o livro inteiro do Estúdio.
        self._filas = {origem: ThreadPoolExecutor(2, thread_name_prefix=origem) for origem in ("texto", "estudio")}
        self._faxina()

    def _faxina(self) -> None:
        """Descarta o que ficou pela metade e as falas que nenhum projeto usa mais."""
        usadas = {b.get("geracao") for p in self.banco.projetos() for b in p["blocos"]}
        soltas = [id for id in self.banco.do_estudio(time.time() - UM_DIA) if id not in usadas]
        self.apagar(*self.banco.por_estado("gerando"), *self.banco.por_estado("erro"), *soltas)

    def arquivo(self, id: str) -> Path:
        return self._pasta / f"{id}.wav"

    def criar(self, pedidos: list[dict], origem: str) -> list[dict]:
        """Põe na fila. Cada pedido tem texto, voz, velocidade e idioma."""
        # Uma matriz por voz, e não por pedido: são 0,5 MB cada. Voz que não existe falha já aqui.
        matrizes = {voz: self._vozes.achar(voz) for voz in {p["voz"] for p in pedidos}}
        linhas = [
            {
                "id": uuid.uuid4().hex, "origem": origem, "texto": p["texto"], "voz": p["voz"],
                "voz_nome": self._vozes.nome(p["voz"]), "idioma": p["idioma"], "velocidade": p["velocidade"],
                "estado": "gerando", "erro": "", "duracao": 0.0, "demora": 0.0, "picos": [], "criada": time.time(),
            }
            for p in pedidos
        ]  # fmt: skip
        self.banco.salvar("geracoes", *linhas)
        abertas = [_Aberta(linha, self.arquivo(linha["id"])) for linha in linhas]
        self._abertas |= {a.linha["id"]: a for a in abertas}
        for aberta in abertas:
            self._filas[origem].submit(self._gerar, aberta, matrizes[aberta.linha["voz"]])
        return [a.agora() for a in abertas]

    def desligar(self) -> None:
        """Larga o que está na fila; ao religar, a faxina descarta o que ficou pela metade."""
        for fila in self._filas.values():
            fila.shutdown(wait=False, cancel_futures=True)
        for aberta in list(self._abertas.values()):
            aberta.cancelar()

    def achar(self, id: str) -> dict | None:
        aberta = self._abertas.get(id)
        return aberta.agora() if aberta else self.banco.achar("geracoes", id)

    def varias(self, ids: list[str]) -> dict[str, dict]:
        # A memória vale mais: com o disco cheio, o fim de uma fala não chega ao banco.
        abertas = {id: aberta.agora() for id in ids if (aberta := self._abertas.get(id))}
        return self.banco.geracoes(ids) | abertas

    def apagar(self, *ids: str) -> None:
        for id in ids:
            if aberta := self._abertas.get(id):
                aberta.cancelar()
            self.arquivo(id).unlink(missing_ok=True)  # antes do banco: com o disco cheio, é isto que abre espaço
        self.banco.apagar("geracoes", *ids)
        for id in ids:
            self._abertas.pop(id, None)

    def _arquivo_novo(self, id: str):
        self.arquivo(id).touch(mode=0o600)
        return self.arquivo(id).open("wb")

    def _gerar(self, aberta: "_Aberta", matriz: np.ndarray) -> None:
        if aberta.cancelada:  # apagada enquanto esperava a vez
            return
        linha, inicio = aberta.linha, time.perf_counter()
        try:
            self._kokoro.abrir()
            inicio = time.perf_counter()
            with self._arquivo_novo(linha["id"]) as saida, wave.open(saida, "wb") as w:
                w.setnchannels(1), w.setsampwidth(2), w.setframerate(TAXA)

                def escrever(som: np.ndarray) -> None:
                    w.writeframes((np.clip(som, -1, 1) * 32767).astype("<i2").tobytes())
                    saida.flush()  # quem está ouvindo lê do mesmo arquivo
                    aberta.avancar(som)

                for som in self.sons(linha["texto"], matriz, linha["velocidade"], linha["idioma"]):
                    if aberta.cancelada:
                        break
                    escrever(som)
                if not aberta.escrito and linha["origem"] == "estudio":
                    escrever(silencio(SEM_FALA))  # um "***" entre dois capítulos não pode travar o projeto
            if not aberta.escrito and not aberta.cancelada:
                raise ValueError("Não há nada para falar nesse texto.")
            fim = {"estado": "pronta", "picos": aberta.picos()}
        except Exception as erro:
            fim = {"estado": "erro", "erro": str(erro) or type(erro).__name__}
        # Tudo de uma vez: quem perguntar no meio não vê uma fala "pronta" sem duração.
        linha.update(
            fim, duracao=round(aberta.escrito / TAXA, 2), demora=round(time.perf_counter() - inicio, 2)
        )
        if aberta.cancelada or linha["estado"] == "erro":
            self.arquivo(linha["id"]).unlink(missing_ok=True)
        try:
            if not aberta.cancelada:
                self.banco.salvar("geracoes", linha)
            self._abertas.pop(linha["id"], None)  # se não deu para salvar, o erro continua visível pela memória
        finally:
            aberta.terminar()
        if aberta.cancelada:  # se o pedido de apagar chegou enquanto salvava
            self.banco.apagar("geracoes", linha["id"])
            self.arquivo(linha["id"]).unlink(missing_ok=True)

    def sons(self, texto: str, matriz: np.ndarray, velocidade: float, idioma: str) -> Iterator[np.ndarray]:
        for trecho in separar_trechos(texto):
            som = self._kokoro.falar(trecho.texto, matriz, velocidade, idioma) if trecho.texto else silencio(0)
            yield np.concatenate([som, silencio(trecho.pausa)])

    def ao_vivo(self, id: str) -> Iterator[bytes] | None:
        """MP3 da fala desde o começo, esperando o que ainda não ficou pronto."""
        aberta = self._abertas.get(id)
        if aberta:
            return em_mp3(aberta.acompanhar())
        return em_mp3(ler(self.arquivo(id))) if self.arquivo(id).exists() else None


class _Aberta:
    """Uma fala sendo criada: o arquivo cresce e quem está ouvindo acompanha."""

    def __init__(self, linha: dict, caminho: Path):
        self.linha, self._caminho = linha, caminho
        self.escrito, self.cancelada, self._acabou = 0, False, False  # escrito = amostras no arquivo
        self._volumes: list[float] = []
        self._mudou = threading.Condition()

    def avancar(self, som: np.ndarray) -> None:
        cheio = np.pad(np.abs(som), (0, -len(som) % BLOCO))
        with self._mudou:
            self._volumes += cheio.reshape(-1, BLOCO).max(1).tolist()
            self.escrito += len(som)
            self._mudou.notify_all()

    def picos(self) -> list[float]:
        volumes = np.array(self._volumes or [0.0])
        partes = np.array_split(volumes, min(PICOS, len(volumes)))
        maior = max(volumes.max(), 0.01)
        return [round(float(p.max() / maior), 3) for p in partes]

    def agora(self) -> dict:
        if self.linha["estado"] != "gerando":
            return dict(self.linha)
        with self._mudou:
            return self.linha | {"duracao": round(self.escrito / TAXA, 2), "picos": self.picos()}

    def cancelar(self) -> None:
        with self._mudou:
            self.cancelada = True
            self._mudou.notify_all()

    def terminar(self) -> None:
        with self._mudou:
            self._acabou = True
            self._mudou.notify_all()

    def acompanhar(self) -> Iterator[bytes]:
        lido, arquivo = 0, None
        try:
            while True:
                with self._mudou:
                    self._mudou.wait_for(lambda: self.escrito > lido or self._acabou or self.cancelada)
                    ate = self.escrito
                if self.cancelada or ate == lido:
                    return
                if arquivo is None:
                    arquivo = self._caminho.open("rb")
                    arquivo.seek(CABECALHO)
                while lido < ate and (som := arquivo.read(min(ate - lido, TAXA) * 2)):
                    lido += len(som) // 2
                    yield som
        finally:
            if arquivo:
                arquivo.close()


def ler(*caminhos: Path, pausa: float = 0.0) -> Iterator[bytes]:
    """O som de um ou mais arquivos .wav, um depois do outro."""
    for i, caminho in enumerate(caminhos):
        if i and pausa:
            yield bytes(int(pausa * TAXA) * 2)
        with wave.open(str(caminho), "rb") as w:
            while som := w.readframes(TAXA):
                yield som


def em_mp3(sons: Iterable[bytes]) -> Iterator[bytes]:
    codificador = lameenc.Encoder()
    codificador.set_bit_rate(128), codificador.set_in_sample_rate(TAXA), codificador.set_channels(1)
    codificador.set_quality(2)
    codificador.silence()
    comecou = False
    for som in sons:
        comecou = True
        if pronto := bytes(codificador.encode(som)):
            yield pronto
    if comecou:  # uma fala apagada antes do primeiro som não tem o que fechar
        yield bytes(codificador.flush())


def em_wav(sons: Iterable[bytes], amostras: int) -> Iterator[bytes]:
    """Cabeçalho .wav seguido do som, sem montar tudo na memória."""
    tamanho = amostras * 2
    yield (
        b"RIFF" + (tamanho + 36).to_bytes(4, "little") + b"WAVEfmt " + (16).to_bytes(4, "little")
        + (1).to_bytes(2, "little") + (1).to_bytes(2, "little") + TAXA.to_bytes(4, "little")
        + (TAXA * 2).to_bytes(4, "little") + (2).to_bytes(2, "little") + (16).to_bytes(2, "little")
        + b"data" + tamanho.to_bytes(4, "little")
    )  # fmt: skip
    yield from sons
