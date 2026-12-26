"""A API do motor. Só atende este computador; o site conversa com ela pelo Next.js."""

import hashlib
import tempfile
import threading
import time
import uuid
import wave
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Annotated, Literal
from urllib.parse import quote, urlsplit

import numpy as np
from fastapi import FastAPI, Form, HTTPException, Request, UploadFile
from fastapi import Path as NoCaminho
from fastapi.exceptions import RequestValidationError
from fastapi.responses import FileResponse, JSONResponse, Response, StreamingResponse
from pydantic import BaseModel, Field
from starlette.middleware.trustedhost import TrustedHostMiddleware

from .banco import Banco
from .config import DADOS, IDIOMAS, MAXIMO_DE_BLOCOS, MAXIMO_DE_LETRAS, PORTA, TAXA, pasta_privada
from .geracoes import Geradora, em_mp3, em_wav, ler
from .kokoro import Kokoro
from .texto import em_blocos, tem_fala
from .vozes import PADRAO, VozInvalida, Vozes

ESTE_COMPUTADOR = ("localhost", "127.0.0.1")
AMOSTRA = "Oi! Esta é a minha voz. Posso ler seus textos, contar histórias e dar vida às suas ideias."
MAXIMO_DO_ENVIO = 60 * 1024 * 1024
PAUSA_ENTRE_BLOCOS = 0.6
PREVIAS = 20  # quantos testes de mistura ficam guardados
# Uma voz pode ser refeita com o mesmo nome: o navegador pergunta sempre antes de repetir o som.
SEMPRE_PERGUNTAR = {"Cache-Control": "no-cache"}
# Os motivos de recusa mais comuns, em português. O resto vira "não é válido".
MOTIVOS = {
    "missing": "não foi enviado",
    "string_too_short": "está vazio",
    "string_too_long": "passa do limite de {max_length} letras",
    "too_long": "passa do limite de {max_length} itens",
    "greater_than_equal": "precisa ser no mínimo {ge}",
    "less_than_equal": "precisa ser no máximo {le}",
}
MIDIA = {"mp3": "audio/mpeg", "wav": "audio/wav", "pcm": "audio/pcm"}

Id = Annotated[str, NoCaminho(pattern="^[0-9a-f]{32}$")]
Idioma = Literal["pt-br", "en-us", "en-gb", "es", "fr-fr", "it", "hi"]
Velocidade = Annotated[float, Field(ge=0.5, le=2.0)]
Formato = Literal["mp3", "wav"]


class PedidoDeFala(BaseModel):
    texto: str = Field(min_length=1, max_length=MAXIMO_DE_LETRAS)
    voz: str = Field(default=PADRAO, max_length=400)
    velocidade: Velocidade = 1.0
    idioma: Idioma = "pt-br"


class Parte(BaseModel):
    voz: str = Field(max_length=60, pattern=r"^[^*+]+$")
    peso: float = Field(gt=0, le=1)


class PedidoDeMistura(BaseModel):
    nome: str = Field(max_length=100)
    partes: list[Parte] = Field(min_length=2, max_length=4)


class Bloco(BaseModel):
    id: str = Field(max_length=40)
    texto: str = Field(max_length=MAXIMO_DE_LETRAS)
    voz: str = Field(max_length=400)
    velocidade: Velocidade = 1.0


class ProjetoNovo(BaseModel):
    titulo: str = Field(default="Sem título", max_length=120)
    texto: str = Field(default="", max_length=20 * MAXIMO_DE_LETRAS)
    voz: str = Field(default=PADRAO, max_length=400)


class Projeto(BaseModel):
    titulo: str = Field(max_length=120)
    idioma: Idioma
    blocos: list[Bloco] = Field(max_length=5 * MAXIMO_DE_BLOCOS)
    mudado: float | None = None  # a versão que a tela conhece; sem ela, salva por cima


class PedidoDeGerar(BaseModel):
    blocos: list[str] | None = None  # sem a lista, todos os que faltam
    mudado: float | None = None


class FalaOpenAI(BaseModel):
    input: str = Field(min_length=1, max_length=MAXIMO_DE_LETRAS)
    voice: str = Field(default=PADRAO, max_length=400)
    model: str = "kokoro"
    response_format: Literal["mp3", "wav", "pcm"] = "mp3"
    speed: Velocidade = 1.0
    language: Idioma = "pt-br"


class SoDesteComputador:
    """Um site qualquer aberto no navegador não pode mandar pedidos para o motor."""

    def __init__(self, app):
        self.app = app

    async def __call__(self, scope, receive, send):
        origem = dict(scope.get("headers", [])).get(b"origin")
        if scope["type"] == "http" and origem and urlsplit(origem.decode("latin-1")).hostname not in ESTE_COMPUTADOR:
            await JSONResponse({"detail": "Pedido de outro site recusado."}, 403)(scope, receive, send)
        else:
            await self.app(scope, receive, send)


def baixar(nome: str, formato: str) -> dict:
    limpo = "".join(c if c.isalnum() or c in " -" else " " for c in nome)
    limpo = "-".join(limpo.split())[:60] or "fala"
    return {"Content-Disposition": f"attachment; filename*=UTF-8''{quote(limpo)}.{formato}"}


def criar_app(kokoro: Kokoro | None = None) -> FastAPI:
    kokoro = kokoro or Kokoro()
    vozes = Vozes()
    banco = Banco(pasta_privada(DADOS) / "super-voz.db")
    geradora = Geradora(banco, kokoro, vozes)
    amostras = pasta_privada(DADOS / "amostras")

    def carregar():
        try:
            kokoro.abrir()
        except Exception as erro:
            print(f"A Kokoro não abriu: {erro}")

    @asynccontextmanager
    async def ligar(_):
        threading.Thread(target=carregar, daemon=True).start()
        yield
        geradora.desligar()

    app = FastAPI(title="Super Voz", lifespan=ligar)
    app.add_middleware(SoDesteComputador)
    app.add_middleware(TrustedHostMiddleware, allowed_hosts=list(ESTE_COMPUTADOR))

    def recusar(pedido: Request, codigo: int, motivo: str):
        # Os clientes da OpenAI esperam o erro num formato diferente do resto.
        corpo = {"error": {"message": motivo, "type": "server_error" if codigo >= 500 else "invalid_request_error"}}
        return JSONResponse(corpo if pedido.url.path.startswith("/v1/") else {"detail": motivo}, codigo)

    @app.exception_handler(VozInvalida)
    async def voz_invalida(pedido: Request, erro: VozInvalida):
        return recusar(pedido, 400, str(erro))

    @app.exception_handler(HTTPException)
    async def recusado(pedido: Request, erro: HTTPException):
        return recusar(pedido, erro.status_code, erro.detail)

    @app.exception_handler(RequestValidationError)
    async def pedido_invalido(pedido: Request, erro: RequestValidationError):
        primeiro = erro.errors()[0]
        campo = ".".join(str(p) for p in primeiro["loc"][1:])
        motivo = MOTIVOS.get(primeiro["type"], "não é válido").format(**primeiro.get("ctx", {}))
        return recusar(pedido, 422, f"O campo {campo} {motivo}.")

    # --- estado ---

    @app.get("/saude")
    def saude():
        return {"pronta": kokoro.pronta, "na_placa": kokoro.na_placa, "erro": kokoro.erro}

    @app.get("/idiomas")
    def idiomas():
        return IDIOMAS

    @app.get("/totais")
    def totais():
        return banco.totais()

    # --- vozes ---

    @app.get("/vozes")
    def listar_vozes():
        return vozes.lista()

    @app.get("/vozes/amostra")
    def amostra(voz: str, texto: Annotated[str, Field(max_length=300)] = ""):
        matriz = vozes.achar(voz)
        texto = texto.strip() or AMOSTRA
        chave = hashlib.sha256(matriz.tobytes() + texto.encode()).hexdigest()
        previa = "+" in voz and voz != PADRAO or texto != AMOSTRA  # um teste de mistura quase nunca se repete
        guardada = amostras / f"{'previa-' if previa else ''}{chave}.mp3"
        if not guardada.exists():
            sons = (
                (np.clip(som, -1, 1) * 32767).astype("<i2").tobytes()
                for som in geradora.sons(texto, matriz, 1.0, "pt-br")
            )
            mp3 = b"".join(em_mp3(sons))
            provisorio = guardada.with_suffix(f".{uuid.uuid4().hex}")
            provisorio.write_bytes(mp3)
            provisorio.chmod(0o600)
            provisorio.rename(guardada)
            for velha in sorted(amostras.glob("previa-*.mp3"), key=lambda a: a.stat().st_mtime)[:-PREVIAS]:
                velha.unlink(missing_ok=True)
        return FileResponse(guardada, media_type="audio/mpeg", headers=SEMPRE_PERGUNTAR)

    @app.get("/vozes/gravacao")
    def gravacao(voz: str):
        return FileResponse(vozes.gravacao(voz), media_type="audio/wav", headers=SEMPRE_PERGUNTAR)

    @app.post("/vozes/misturar", status_code=201)
    def misturar(pedido: PedidoDeMistura):
        return vozes.misturar(pedido.nome, [p.model_dump() for p in pedido.partes])

    @app.post("/vozes/clonar", status_code=201)
    def clonar(nome: Annotated[str, Form(max_length=100)], audio: UploadFile, autorizado: Annotated[bool, Form()] = False):
        if not autorizado:
            raise HTTPException(400, "Confirme que a voz é sua ou que você tem autorização para cloná-la.")
        if (audio.size or 0) > MAXIMO_DO_ENVIO:
            raise HTTPException(413, "O arquivo passa de 60 MB. Envie um trecho menor.")
        with tempfile.NamedTemporaryFile() as arquivo:
            while pedaco := audio.file.read(1 << 20):
                arquivo.write(pedaco)
            arquivo.flush()
            return vozes.clonar(nome, Path(arquivo.name))

    @app.delete("/vozes", status_code=204)
    def apagar_voz(voz: str):
        vozes.apagar(voz)

    # --- falas ---

    @app.post("/geracoes", status_code=201)
    def gerar(pedido: PedidoDeFala):
        if not tem_fala(pedido.texto):
            raise HTTPException(400, "Escreva um texto para a voz falar.")
        return geradora.criar([pedido.model_dump()], "texto")[0]

    @app.get("/geracoes")
    def historico(busca: str = "", antes: float = 0, limite: Annotated[int, Field(ge=1, le=100)] = 30):
        linhas = banco.historico(busca, antes or time.time() + 1, limite)
        return [geradora.achar(linha["id"]) or linha for linha in linhas]

    def achar_fala(id: str) -> dict:
        if fala := geradora.achar(id):
            return fala
        raise HTTPException(404, "Essa fala não existe mais.")

    @app.get("/geracoes/{id}")
    def uma_fala(id: Id):
        return achar_fala(id)

    @app.delete("/geracoes/{id}", status_code=204)
    def apagar_fala(id: Id):
        geradora.apagar(id)

    @app.get("/geracoes/{id}/ao-vivo")
    def ouvir_ao_vivo(id: Id):
        achar_fala(id)
        if sons := geradora.ao_vivo(id):
            return StreamingResponse(sons, media_type="audio/mpeg", headers={"Cache-Control": "no-store"})
        raise HTTPException(404, "O áudio dessa fala não existe mais.")

    @app.get("/geracoes/{id}/audio")
    def ouvir(id: Id, formato: Formato = "wav", anexo: bool = False):
        fala = achar_fala(id)
        arquivo = geradora.arquivo(id)
        if fala["estado"] != "pronta" or not arquivo.exists():
            raise HTTPException(409, "Essa fala ainda não está pronta.")
        extras = baixar(f"{fala['voz_nome']} {fala['texto'][:40]}", formato) if anexo else {}
        if formato == "wav":
            return FileResponse(arquivo, media_type=MIDIA["wav"], headers=extras)
        return StreamingResponse(em_mp3(ler(arquivo)), media_type=MIDIA["mp3"], headers=extras)

    # --- projetos do estúdio ---

    mexendo = threading.Lock()  # ler, mudar e salvar um projeto é um passo só

    def achar_projeto(id: str) -> dict:
        if projeto := banco.achar("projetos", id):
            return projeto
        raise HTTPException(404, "Esse projeto não existe mais.")

    def falas_de(projeto: dict) -> dict[str, dict]:
        return geradora.varias([b["geracao"] for b in projeto["blocos"] if b["geracao"]])

    def com_audio(projeto: dict, falas: dict[str, dict]) -> set[str]:
        """Os blocos com áudio feito, ou na fila, com o texto, a voz, a velocidade e o idioma de agora."""
        nascimento = {voz: vozes.criada(voz) for voz in {b["voz"] for b in projeto["blocos"]}}
        return {
            b["id"] for b in projeto["blocos"]
            if (f := falas.get(b["geracao"] or "")) and f["estado"] != "erro" and f["idioma"] == projeto["idioma"]
            and all(f[campo] == b[campo] for campo in ("texto", "voz", "velocidade"))
            and f["criada"] >= nascimento[b["voz"]]  # senão é de outra voz, apagada, que tinha o mesmo nome
        }  # fmt: skip

    @app.get("/projetos")
    def listar_projetos():
        return [
            {
                "id": p["id"], "titulo": p["titulo"], "mudado": p["mudado"], "blocos": len(p["blocos"]),
                "vozes": list(dict.fromkeys(b["voz"] for b in p["blocos"]))[:5],
                "duracao": sum(f["duracao"] for f in falas_de(p).values()),
            }
            for p in banco.projetos()
        ]  # fmt: skip

    @app.post("/projetos", status_code=201)
    def criar_projeto(novo: ProjetoNovo):
        vozes.achar(novo.voz)
        textos = em_blocos(novo.texto, MAXIMO_DE_LETRAS, MAXIMO_DE_BLOCOS) or [""]
        agora = time.time()
        projeto = {
            "id": uuid.uuid4().hex, "titulo": novo.titulo.strip() or "Sem título", "idioma": "pt-br",
            "blocos": [{"id": uuid.uuid4().hex, "texto": t, "voz": novo.voz, "velocidade": 1.0, "geracao": None} for t in textos],
            "criado": agora, "mudado": agora,
        }  # fmt: skip
        banco.salvar("projetos", projeto)
        return projeto | {"falas": {}}

    @app.get("/projetos/{id}")
    def abrir_projeto(id: Id):
        projeto = achar_projeto(id)
        return projeto | {"falas": falas_de(projeto)}

    @app.put("/projetos/{id}")
    def salvar_projeto(id: Id, novo: Projeto):
        with mexendo:
            projeto = achar_projeto(id)
            conteudo = novo.model_dump(exclude={"mudado"})
            igual = all(projeto[campo] == conteudo[campo] for campo in ("titulo", "idioma")) and conteudo["blocos"] == [
                {campo: b[campo] for campo in Bloco.model_fields} for b in projeto["blocos"]
            ]  # o mesmo salvamento, repetido porque a resposta se perdeu, não é conflito
            if novo.mudado and novo.mudado != projeto["mudado"] and not igual:
                raise HTTPException(409, "Este projeto mudou em outra aba, e o que você fez aqui ainda não foi salvo.")
            # O áudio de cada bloco é assunto do motor: um salvamento atrasado não desfaz o que acabou de ser gerado.
            geracoes = {b["id"]: b["geracao"] for b in projeto["blocos"]}
            projeto |= conteudo | {"mudado": time.time()}
            for bloco in projeto["blocos"]:
                bloco["geracao"] = geracoes.get(bloco["id"])
            banco.salvar("projetos", projeto)
        resposta = {"mudado": projeto["mudado"]}
        if not novo.mudado:  # salvou por cima de outra aba: os áudios que esta conhecia podem ter mudado
            resposta |= {"geracoes": {b["id"]: b["geracao"] for b in projeto["blocos"]}, "falas": falas_de(projeto)}
        return resposta

    @app.post("/projetos/{id}/gerar")
    def gerar_blocos(id: Id, pedido: PedidoDeGerar):
        """Põe na fila os blocos que faltam. Um bloco com problema não impede os outros."""
        with mexendo:
            projeto = achar_projeto(id)
            if pedido.mudado and pedido.mudado != projeto["mudado"]:
                raise HTTPException(409, "Este projeto mudou em outra aba.")
            falas = falas_de(projeto)
            feitos = com_audio(projeto, falas)
            faltam = [
                b for b in projeto["blocos"]
                if b["texto"].strip() and b["id"] not in feitos and (pedido.blocos is None or b["id"] in pedido.blocos)
            ]  # fmt: skip
            quebradas = {}
            for voz in {b["voz"] for b in faltam}:
                try:
                    vozes.achar(voz)
                except VozInvalida as erro:
                    quebradas[voz] = f"{erro} Troque a voz dos blocos que ficaram sem áudio."
            fila = [b for b in faltam if b["voz"] not in quebradas]
            # O áudio velho que ainda estava sendo criado não serve mais.
            geradora.apagar(*(b["geracao"] for b in fila if falas.get(b["geracao"] or "", {}).get("estado") == "gerando"))
            pedidos = [{c: b[c] for c in ("texto", "voz", "velocidade")} | {"idioma": projeto["idioma"]} for b in fila]
            novas = geradora.criar(pedidos, "estudio")
            for bloco, fala in zip(fila, novas):
                bloco["geracao"] = fala["id"]
            if novas:
                projeto["mudado"] = time.time()
                banco.salvar("projetos", projeto)
        return {
            "mudado": projeto["mudado"], "problema": " ".join(quebradas.values()),
            "geracoes": {b["id"]: b["geracao"] for b in fila}, "falas": {f["id"]: f for f in novas},
        }  # fmt: skip

    @app.delete("/projetos/{id}", status_code=204)
    def apagar_projeto(id: Id):
        with mexendo:
            geradora.apagar(*(b["geracao"] for b in achar_projeto(id)["blocos"] if b["geracao"]))
            banco.apagar("projetos", id)

    @app.get("/projetos/{id}/audio")
    def exportar(id: Id, formato: Formato = "mp3"):
        projeto = achar_projeto(id)
        falas = falas_de(projeto)
        feitos = com_audio(projeto, falas)
        com_texto = [b for b in projeto["blocos"] if b["texto"].strip()]
        prontas = [
            f for b in com_texto
            if b["id"] in feitos and (f := falas[b["geracao"]])["estado"] == "pronta" and geradora.arquivo(f["id"]).exists()
        ]  # fmt: skip
        if not prontas or len(prontas) < len(com_texto):
            raise HTTPException(409, "Gere todos os blocos antes de exportar.")
        arquivos = [geradora.arquivo(f["id"]) for f in prontas]
        sons = ler(*arquivos, pausa=PAUSA_ENTRE_BLOCOS)
        if formato == "wav":
            amostras_ = int(PAUSA_ENTRE_BLOCOS * TAXA) * (len(arquivos) - 1)
            for arquivo in arquivos:
                with wave.open(str(arquivo), "rb") as w:
                    amostras_ += w.getnframes()
            sons = em_wav(sons, amostras_)
        else:
            sons = em_mp3(sons)
        return StreamingResponse(sons, media_type=MIDIA[formato], headers=baixar(projeto["titulo"], formato))

    # --- o mesmo formato da OpenAI ---

    @app.get("/v1/models")
    def modelos():
        return {"object": "list", "data": [{"id": "kokoro", "object": "model", "created": 0, "owned_by": "local"}]}

    @app.get("/v1/audio/voices")
    def nomes_das_vozes():
        return {"voices": [{"id": v["id"], "name": v["nome"]} for v in vozes.lista()]}

    @app.post("/v1/audio/speech")
    def fala_openai(pedido: FalaOpenAI):
        matriz = vozes.achar(pedido.voice)
        sons = (
            (np.clip(som, -1, 1) * 32767).astype("<i2").tobytes()
            for som in geradora.sons(pedido.input, matriz, pedido.speed, pedido.language)
        )
        # O primeiro trecho sai antes da resposta: se algo falhar, dá tempo de avisar.
        try:
            primeiro = next(sons, b"")
        except Exception as erro:
            raise HTTPException(500, str(erro) or type(erro).__name__) from erro
        if not primeiro:
            raise HTTPException(400, "Não há nada para falar nesse texto.")

        def todos():
            yield primeiro
            yield from sons

        if pedido.response_format == "wav":
            inteiro = b"".join(todos())
            return Response(b"".join(em_wav([inteiro], len(inteiro) // 2)), media_type=MIDIA["wav"])
        saida = em_mp3(todos()) if pedido.response_format == "mp3" else todos()
        return StreamingResponse(saida, media_type=MIDIA[pedido.response_format])

    return app


def main() -> None:
    import uvicorn

    uvicorn.run(criar_app(), host="127.0.0.1", port=PORTA, log_level="warning", timeout_graceful_shutdown=2)
