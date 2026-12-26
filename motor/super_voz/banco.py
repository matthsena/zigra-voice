"""Histórico e projetos, num arquivo SQLite."""

import json
import sqlite3
import threading
import unicodedata
from pathlib import Path

TABELAS = """
create table if not exists geracoes (
    id text primary key, origem text not null, texto text not null, voz text not null, voz_nome text not null,
    idioma text not null, velocidade real not null, estado text not null, erro text not null default '',
    duracao real not null default 0, demora real not null default 0, picos text not null default '[]',
    criada real not null
);
create index if not exists geracoes_por_data on geracoes (origem, criada desc);
create table if not exists projetos (
    id text primary key, titulo text not null, idioma text not null, blocos text not null,
    criado real not null, mudado real not null
);
"""


def simples(texto: str) -> str:
    """Sem acentos nem maiúsculas: quem busca "agua" acha "Água"."""
    return "".join(c for c in unicodedata.normalize("NFD", texto) if not unicodedata.combining(c)).casefold()


class Banco:
    def __init__(self, caminho: Path):
        self._conexao = sqlite3.connect(caminho, check_same_thread=False, isolation_level=None)
        caminho.chmod(0o600)
        self._conexao.row_factory = sqlite3.Row
        self._conexao.create_function("simples", 1, simples, deterministic=True)
        self._conexao.executescript(TABELAS)
        self._trava = threading.Lock()

    def _rodar(self, sql: str, *valores) -> list[dict]:
        with self._trava:
            linhas = [dict(linha) for linha in self._conexao.execute(sql, valores)]
        for linha in linhas:
            for coluna in {"picos", "blocos"} & linha.keys():
                linha[coluna] = json.loads(linha[coluna])
        return linhas

    def salvar(self, tabela: str, *linhas: dict) -> None:
        """Todas de uma vez ou nenhuma: um projeto grande tem milhares."""
        if not linhas:
            return
        colunas = list(linhas[0])
        valores = [
            [json.dumps(v, ensure_ascii=False) if isinstance(v, list) else v for v in map(linha.get, colunas)]
            for linha in linhas
        ]
        mudar = ", ".join(f"{c} = excluded.{c}" for c in colunas if c != "id")
        with self._trava, self._conexao:
            self._conexao.execute("begin")
            self._conexao.executemany(
                f"insert into {tabela} ({', '.join(colunas)}) values ({', '.join('?' * len(colunas))}) "
                f"on conflict (id) do update set {mudar}",
                valores,
            )

    def achar(self, tabela: str, id: str) -> dict | None:
        return next(iter(self._rodar(f"select * from {tabela} where id = ?", id)), None)

    def apagar(self, tabela: str, *ids: str) -> None:
        with self._trava, self._conexao:
            self._conexao.execute("begin")
            self._conexao.executemany(f"delete from {tabela} where id = ?", [(id,) for id in ids])

    def historico(self, busca: str, antes: float, limite: int) -> list[dict]:
        busca = "%" + simples(busca).replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_") + "%"
        return self._rodar(
            "select * from geracoes where origem = 'texto' and estado != 'erro' and criada < ? "
            "and (simples(texto) like ? escape '\\' or simples(voz_nome) like ? escape '\\') order by criada desc limit ?",
            antes, busca, busca, limite,
        )  # fmt: skip

    def totais(self) -> dict:
        return self._rodar(
            "select count(*) as falas, coalesce(sum(length(texto)), 0) as letras, "
            "coalesce(sum(duracao), 0) as segundos from geracoes where estado = 'pronta' and origem = 'texto'"
        )[0]

    def projetos(self) -> list[dict]:
        return self._rodar("select * from projetos order by mudado desc")

    def geracoes(self, ids: list[str]) -> dict[str, dict]:
        achadas = (self.achar("geracoes", id) for id in dict.fromkeys(ids))
        return {g["id"]: g for g in achadas if g}

    def por_estado(self, estado: str) -> list[str]:
        return [g["id"] for g in self._rodar("select id from geracoes where estado = ?", estado)]

    def do_estudio(self, ate: float) -> list[str]:
        return [
            g["id"] for g in self._rodar("select id from geracoes where origem = 'estudio' and criada < ?", ate)
        ]
