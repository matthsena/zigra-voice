"""A Kokoro 1.0 na placa de vídeo (ou no processador, se não houver placa)."""

import threading

import numpy as np

from .config import TAXA, arquivo_modelo
from .texto import fonemas, limpar


class Kokoro:
    def __init__(self):
        self._trava = threading.Lock()  # uma frase por vez: pedidos simultâneos se revezam
        self._modelo = None
        self.na_placa = False
        self.erro = ""

    @property
    def pronta(self) -> bool:
        return self._modelo is not None

    def abrir(self) -> None:
        with self._trava:
            if self._modelo:
                return
            try:
                self._modelo = self._carregar()
                self.erro = ""
            except Exception as erro:
                self.erro = str(erro)
                raise

    def _carregar(self):
        import onnxruntime as ort
        from kokoro_onnx import Kokoro as Modelo

        ort.preload_dlls()
        ort.set_default_logger_severity(3)
        opcoes = ort.SessionOptions()
        opcoes.log_severity_level = 3
        cuda = (
            "CUDAExecutionProvider",
            # Sem a primeira opção, a memória de vídeo reservada dobra a cada frase longa. A segunda
            # evita recalibrar o cuDNN a cada frase, porque cada uma tem um tamanho novo.
            {"arena_extend_strategy": "kSameAsRequested", "cudnn_conv_algo_search": "DEFAULT"},
        )
        sessao = ort.InferenceSession(
            str(arquivo_modelo("kokoro-v1.0.fp16-gpu.onnx")), opcoes, providers=[cuda, "CPUExecutionProvider"]
        )
        self.na_placa = "CUDAExecutionProvider" in sessao.get_providers()
        modelo = Modelo.from_session(sessao, str(arquivo_modelo("voices-v1.0.bin")))
        modelo.create("olá", voice="pf_dora", lang="pt-br")  # a primeira frase é sempre a mais lenta
        return modelo

    def falar(self, texto: str, voz: np.ndarray, velocidade: float = 1.0, idioma: str = "pt-br") -> np.ndarray:
        """Um trecho de texto vira som mono de 24 kHz, entre -1 e 1."""
        sons = fonemas(limpar(texto, idioma), idioma)
        if not any(c.isalpha() for c in sons):
            return np.zeros(0, np.float32)
        self.abrir()
        with self._trava:
            return self._modelo.create(sons, voice=voz, speed=velocidade, is_phonemes=True)[0]


def silencio(segundos: float) -> np.ndarray:
    return np.zeros(int(segundos * TAXA), np.float32)
