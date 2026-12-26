"use client";

import { FileUp, Plus, Trash2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import useSWR from "swr";
import { mensagem, pedir, useVozes, VOZ_PADRAO, type Projeto, type ResumoDeProjeto } from "@/lib/api";
import { lerTexto } from "@/lib/arquivo";
import { dia, relogio } from "@/lib/formato";
import { useGuardado } from "@/lib/guardado";
import { Botao, BotaoIcone, estiloDeBotao } from "./botoes";
import { estiloDeCampo, Problema, Titulo } from "./campos";
import { EscolherVoz } from "./escolher-voz";
import { Confirmar, Janela } from "./janela";
import { Selo } from "./selo";
import { useTocador } from "./tocador";

export function Projetos() {
  const { data, error, isLoading, mutate } = useSWR<ResumoDeProjeto[]>("/projetos", (c: string) => pedir<ResumoDeProjeto[]>(c));
  const [criando, setCriando] = useState(false);
  const [apagando, setApagando] = useState<ResumoDeProjeto | null>(null);
  const [problema, setProblema] = useState("");
  const { achar } = useVozes();
  const { fechar } = useTocador();

  async function apagar(id: string) {
    try {
      fechar(id);
      await pedir(`/projetos/${id}`, { metodo: "DELETE" });
      await mutate();
    } catch (erro) {
      setProblema(mensagem(erro));
    }
  }

  return (
    <>
      <Titulo
        ajuda="Para textos longos: livros, roteiros e diálogos. Cada parágrafo pode ter a própria voz, e no fim tudo vira um arquivo só."
        acoes={
          <Botao estilo="principal" onClick={() => setCriando(true)}>
            <Plus /> Novo projeto
          </Botao>
        }
      >
        Estúdio
      </Titulo>
      <Problema>{problema || (error && mensagem(error))}</Problema>
      <ul className="divide-y divide-linha border-y border-linha empty:hidden">
        {data?.map((p) => (
          <li key={p.id} className="relative flex items-center gap-4 py-4 hover:bg-campo/50">
            <span className="flex w-24 shrink-0 -space-x-4 pl-1">
              {p.vozes.slice(0, 4).map((voz) => (
                <Selo key={voz} assinatura={achar(voz).assinatura} className="size-9" />
              ))}
            </span>
            <span className="min-w-0 flex-1">
              <Link href={`/estudio/${p.id}`} className="block truncate font-medium after:absolute after:inset-0">
                {p.titulo}
              </Link>
              <span className="block text-sm text-suave">
                {p.blocos} {p.blocos === 1 ? "bloco" : "blocos"}, {relogio(p.duracao)} de áudio, {dia(p.mudado).toLowerCase()}
              </span>
            </span>
            <BotaoIcone rotulo={`Apagar ${p.titulo}`} onClick={() => setApagando(p)} className="relative z-10">
              <Trash2 />
            </BotaoIcone>
          </li>
        ))}
      </ul>
      {!data?.length && !isLoading && !error && <p className="py-16 text-center text-suave">Nenhum projeto ainda. Crie um e cole o seu texto.</p>}
      {criando && <NovoProjeto aoFechar={() => setCriando(false)} />}
      {apagando && (
        <Confirmar titulo={`Apagar ${apagando.titulo}?`} acao="Apagar projeto" aoConfirmar={() => apagar(apagando.id)} aoFechar={() => setApagando(null)}>
          Os textos e os áudios deste projeto são apagados de vez.
        </Confirmar>
      )}
    </>
  );
}

function NovoProjeto({ aoFechar }: { aoFechar: () => void }) {
  const [titulo, setTitulo] = useState("");
  const [texto, setTexto] = useState("");
  const [vozAtual] = useGuardado("voz", VOZ_PADRAO);
  const [voz, setVoz] = useState(vozAtual);
  const [problema, setProblema] = useState("");
  const [criando, setCriando] = useState(false);
  const rota = useRouter();

  async function criar() {
    setCriando(true);
    try {
      const projeto = await pedir<Projeto>("/projetos", { corpo: { titulo, texto, voz } });
      aoFechar(); // o Next guarda esta página como está: sem isto, a janela estaria aberta na volta
      rota.push(`/estudio/${projeto.id}`);
    } catch (erro) {
      setProblema(mensagem(erro));
      setCriando(false);
    }
  }

  return (
    <Janela titulo="Novo projeto" aoFechar={aoFechar} larga>
      <form
        className="space-y-4 overflow-y-auto px-5 pb-5"
        onSubmit={(e) => {
          e.preventDefault();
          criar();
        }}
      >
        <label className="block">
          <span className="mb-1.5 block text-sm font-medium">Título</span>
          <input value={titulo} onChange={(e) => setTitulo(e.target.value)} maxLength={120} className={estiloDeCampo} />
        </label>
        <div>
          <p className="mb-1.5 text-sm font-medium">Voz inicial</p>
          <EscolherVoz valor={voz} aoMudar={setVoz} />
        </div>
        <label className="block">
          <span className="mb-1.5 block text-sm font-medium">Texto (cada parágrafo vira um bloco)</span>
          <textarea value={texto} onChange={(e) => setTexto(e.target.value)} rows={8} className="w-full rounded-lg border border-linha bg-painel p-3" />
        </label>
        <Problema>{problema}</Problema>
        <div className="flex flex-wrap justify-between gap-2">
          <label className={`${estiloDeBotao("leve")} has-focus-visible:outline-2 has-focus-visible:outline-(--voz)`}>
            <FileUp /> Abrir .txt
            <input
              type="file"
              accept=".txt,.md,text/plain"
              className="sr-only"
              onChange={async (e) => {
                const arquivo = e.target.files?.[0];
                e.target.value = "";
                if (!arquivo) return;
                setTexto(await lerTexto(arquivo));
                if (!titulo) setTitulo(arquivo.name.replace(/\.[^.]+$/, "").slice(0, 120));
              }}
            />
          </label>
          <Botao type="submit" estilo="principal" disabled={criando}>
            Criar projeto
          </Botao>
        </div>
      </form>
    </Janela>
  );
}
