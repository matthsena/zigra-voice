"use client";

import { ArrowDown, ArrowLeft, ArrowUp, Download, ListMusic, LoaderCircle, Plus, RefreshCw, Trash2, Users } from "lucide-react";
import Link from "next/link";
import { memo, useCallback, useEffect, useMemo, useState } from "react";
import useSWR from "swr";
import { mensagem, pedir, sumiu, useInsistir, useVozes, type Bloco, type Fala, type Projeto } from "@/lib/api";
import { relogio } from "@/lib/formato";
import { useProjeto } from "@/lib/projeto";
import { MenuDeFormato } from "./baixar";
import { Botao, BotaoIcone, estiloDeBotao } from "./botoes";
import { EscolherIdioma, Problema } from "./campos";
import { JanelaDeVozes } from "./escolher-voz";
import { corDaVoz, Selo } from "./selo";
import { BotaoTocar, faixaDaFala, useTocador } from "./tocador";

const RITMOS = [0.75, 0.9, 1, 1.1, 1.25, 1.5];

export function Estudio({ id }: { id: string }) {
  // O SWR mostra antes a cópia da última visita. O editor só pode nascer com a resposta de agora,
  // senão a primeira tecla salvaria o texto velho por cima do novo.
  const [chegou, setChegou] = useState(false);
  const { data, error, mutate } = useSWR<Projeto>(`/projetos/${id}`, (c: string) => pedir<Projeto>(c), {
    // Depois de aberto, quem manda é o que está na tela.
    revalidateOnFocus: false,
    revalidateOnReconnect: false,
    dedupingInterval: 0,
    shouldRetryOnError: false,
    onSuccess: () => setChegou(true),
  });
  useInsistir(chegou ? null : error, mutate);
  if (data && chegou) return <Editor inicial={data} />;
  if (!error) return <p className="text-suave">Abrindo o projeto</p>;
  return (
    <div className="space-y-4">
      <Problema>{mensagem(error)}</Problema>
      <Link href="/estudio" className={estiloDeBotao()}>
        <ArrowLeft /> Voltar aos projetos
      </Link>
    </div>
  );
}

/** O áudio de um bloco só vale se foi feito com o mesmo texto, voz, velocidade e idioma. O motor confere igual ao exportar. */
function emDia(bloco: Bloco, idioma: string, vozCriada: number, fala?: Fala) {
  return Boolean(
    fala &&
      fala.estado !== "erro" &&
      fala.texto === bloco.texto &&
      fala.voz === bloco.voz &&
      fala.velocidade === bloco.velocidade &&
      fala.idioma === idioma &&
      fala.criada >= vozCriada, // senão é de outra voz, apagada, que tinha o mesmo nome
  );
}

function Editor({ inicial }: { inicial: Projeto }) {
  const { id } = inicial;
  const { titulo, idioma, blocos, mudar, salvo, naoSalvou, manterEsta, gerar: pedirAudio, falas, setFalas } = useProjeto(inicial);
  const [problema, setProblema] = useState("");
  const [pedindo, setPedindo] = useState(false);
  const [vozDeTodos, setVozDeTodos] = useState(false);
  const { achar } = useVozes();
  const { tocar, faixa } = useTocador();

  // --- acompanhar o que está sendo gerado ---
  // Só o começo da fila, porque o motor cria na ordem, e uma rodada só depois da outra.
  const criando = Object.values(falas).filter((f) => f.estado === "gerando");
  const proximas = criando
    .sort((a, b) => a.criada - b.criada)
    .slice(0, 12)
    .map((f) => f.id)
    .join(",");
  useEffect(() => {
    if (!proximas) return;
    let espera = 0;
    let saiu = false;
    async function olhar() {
      const novas = await Promise.all(
        proximas.split(",").map((f) =>
          pedir<Fala>(`/geracoes/${f}`).catch((erro) => (sumiu(erro) ? { id: f, estado: "erro" as const, erro: "A geração parou no meio. Gere de novo." } : { id: f })),
        ),
      );
      if (saiu) return;
      setFalas((atuais) => ({ ...atuais, ...Object.fromEntries(novas.map((f) => [f.id, { ...atuais[f.id], ...f }])) }));
      espera = window.setTimeout(olhar, 400);
    }
    espera = window.setTimeout(olhar, 400);
    return () => {
      saiu = true;
      clearTimeout(espera);
    };
  }, [proximas, setFalas]);

  /** Sem dizer quais, gera todos os blocos que faltam. */
  const gerar = useCallback(
    async (quais?: string[]) => {
      setPedindo(true);
      setProblema("");
      try {
        const feito = await pedirAudio(quais);
        if (!feito) return;
        setProblema(feito.problema);
        const primeira = quais && Object.values(feito.falas)[0];
        if (primeira) tocar(faixaDaFala(primeira, id));
      } catch (erro) {
        setProblema(mensagem(erro));
      } finally {
        setPedindo(false);
      }
    },
    [id, pedirAudio, tocar],
  );

  // Sempre as mesmas funções: escrever num bloco não redesenha os outros.
  const acoes = useMemo(() => {
    const editar = (mudanca: (lista: Bloco[]) => Bloco[]) => mudar((projeto) => ({ blocos: mudanca(projeto.blocos) }));
    return {
      gerar,
      editar,
      mudar: (alvo: string, novo: Partial<Bloco>) => editar((lista) => lista.map((b) => (b.id === alvo ? { ...b, ...novo } : b))),
      mover: (alvo: string, passo: number) =>
        editar((lista) => {
          const de = lista.findIndex((b) => b.id === alvo);
          return lista.toSpliced(de, 1).toSpliced(de + passo, 0, lista[de]);
        }),
      apagar: (alvo: string) => editar((lista) => lista.filter((b) => b.id !== alvo)),
      inserir: (depoisDe: string) => {
        const novo = crypto.randomUUID();
        editar((lista) => {
          const vizinho = lista.findIndex((b) => b.id === depoisDe);
          return lista.toSpliced(vizinho + 1, 0, { ...lista[vizinho], id: novo, texto: "", geracao: null });
        });
        requestAnimationFrame(() => document.getElementById(`texto-${novo}`)?.focus());
      },
    };
  }, [gerar, mudar]);

  const criadas = new Map([...new Set(blocos.map((b) => b.voz))].map((voz) => [voz, achar(voz).criada]));
  const falaDe = (b: Bloco) => (b.geracao ? falas[b.geracao] : undefined);
  const atualizado = (b: Bloco) => emDia(b, idioma, criadas.get(b.voz) ?? 0, falaDe(b));
  const comTexto = blocos.filter((b) => b.texto.trim());
  const faltam = comTexto.filter((b) => !atualizado(b)).length;
  const tudoPronto = comTexto.length > 0 && !faltam && !criando.length;
  const total = comTexto.reduce((soma, b) => soma + (falaDe(b)?.duracao ?? 0), 0);

  return (
    <>
      <div className="mb-4 flex items-center justify-between gap-4 text-sm text-suave">
        <Link href="/estudio" className="inline-flex items-center gap-1.5 hover:text-tinta">
          <ArrowLeft className="size-4" /> Projetos
        </Link>
        <span role="status">{salvo === "sim" ? "Salvo" : salvo === "não" ? "Salvando" : "Não salvou"}</span>
      </div>
      <input
        value={titulo}
        onChange={(e) => mudar({ titulo: e.target.value })}
        maxLength={120}
        aria-label="Título do projeto"
        className="w-full rounded-lg bg-transparent text-2xl font-semibold tracking-tight outline-offset-4"
      />
      <div className="sticky top-0 z-10 mt-4 flex flex-wrap items-center gap-2 border-b border-linha bg-fundo py-3">
        <Botao estilo="principal" onClick={() => gerar()} disabled={!faltam || pedindo || criando.length > 0}>
          {criando.length ? <LoaderCircle className="animate-spin" /> : <RefreshCw />}
          {criando.length ? "Gerando" : faltam ? `Gerar ${faltam} ${faltam === 1 ? "bloco" : "blocos"}` : "Tudo gerado"}
        </Botao>
        <Botao onClick={() => tocar(comTexto.map((b) => faixaDaFala(falaDe(b)!, id)))} disabled={!tudoPronto}>
          <ListMusic /> Ouvir tudo
        </Botao>
        {tudoPronto && salvo === "sim" ? (
          <MenuDeFormato endereco={(formato) => `/api/projetos/${id}/audio?formato=${formato}`}>
            <Download /> Exportar
          </MenuDeFormato>
        ) : (
          <Botao disabled title={tudoPronto ? "Falta salvar o projeto" : "Gere todos os blocos para exportar"}>
            <Download /> Exportar
          </Botao>
        )}
        <Botao estilo="leve" onClick={() => setVozDeTodos(true)}>
          <Users /> Uma voz para todos
        </Botao>
        <div className="ml-auto flex items-center gap-3">
          <span className="text-sm text-suave">{relogio(total)}</span>
          <div className="w-44">
            <EscolherIdioma aria-label="Idioma do texto" valor={idioma} aoMudar={(novo) => mudar({ idioma: novo })} />
          </div>
        </div>
      </div>
      <div className="mt-3 space-y-2">
        <Problema>{problema}</Problema>
        <Problema>{naoSalvou}</Problema>
        {salvo === "conflito" && (
          <div className="flex flex-wrap gap-2">
            <Botao onClick={() => location.reload()}>Abrir a versão da outra aba</Botao>
            <Botao estilo="leve" onClick={manterEsta}>
              Ficar com esta
            </Botao>
          </div>
        )}
      </div>
      <ol>
        {blocos.map((bloco, i) => (
          <LinhaDoBloco
            key={bloco.id}
            projeto={id}
            bloco={bloco}
            fala={falaDe(bloco)}
            atualizada={atualizado(bloco)}
            noAr={Boolean(bloco.geracao) && faixa?.chave === bloco.geracao}
            primeiro={i === 0}
            ultimo={i === blocos.length - 1}
            acoes={acoes}
          />
        ))}
      </ol>
      <Botao className="mt-4" onClick={() => acoes.inserir(blocos[blocos.length - 1].id)}>
        <Plus /> Adicionar bloco
      </Botao>
      {vozDeTodos && (
        <JanelaDeVozes atual="" aoFechar={() => setVozDeTodos(false)} aoEscolher={(voz) => acoes.editar((lista) => lista.map((b) => ({ ...b, voz })))} />
      )}
    </>
  );
}

type Acoes = {
  gerar: (quais: string[]) => void;
  mudar: (alvo: string, novo: Partial<Bloco>) => void;
  mover: (alvo: string, passo: number) => void;
  inserir: (depoisDe: string) => void;
  apagar: (alvo: string) => void;
};

const LinhaDoBloco = memo(function LinhaDoBloco({
  projeto,
  bloco,
  fala,
  atualizada,
  noAr,
  primeiro,
  ultimo,
  acoes,
}: {
  projeto: string;
  bloco: Bloco;
  fala?: Fala;
  atualizada: boolean;
  noAr: boolean;
  primeiro: boolean;
  ultimo: boolean;
  acoes: Acoes;
}) {
  const [trocando, setTrocando] = useState(false);
  const { achar } = useVozes();
  const voz = achar(bloco.voz);
  const gerando = fala?.estado === "gerando";
  const situacao = gerando ? "Gerando" : fala?.estado === "erro" ? fala.erro : atualizada ? relogio(fala!.duracao) : fala ? "Mudou, gere de novo" : "";
  return (
    <li
      style={corDaVoz(voz.assinatura)}
      className={`group grid grid-cols-[1fr_auto] gap-x-4 gap-y-2 border-b border-linha py-4 md:grid-cols-[10rem_1fr_auto] ${noAr ? "bg-(--voz-clara)" : ""}`}
    >
      <button type="button" onClick={() => setTrocando(true)} title="Trocar voz" className="flex h-10 min-w-0 items-center gap-2.5 rounded-lg px-2 text-left hover:bg-campo">
        <Selo assinatura={voz.assinatura} className="size-8" />
        <span className="truncate text-sm font-medium">{voz.nome}</span>
      </button>
      <div className="col-span-2 row-start-2 min-w-0 px-2 md:col-span-1 md:col-start-2 md:row-start-1">
        <div className="campo-que-cresce text-lg leading-relaxed" data-texto={bloco.texto}>
          <textarea
            id={`texto-${bloco.id}`}
            value={bloco.texto}
            onChange={(e) => acoes.mudar(bloco.id, { texto: e.target.value })}
            rows={1}
            maxLength={50_000}
            aria-label="Texto do bloco"
            placeholder="Escreva a fala deste bloco"
            className="bg-transparent outline-none placeholder:text-suave"
          />
        </div>
        <div className="mt-1 flex min-h-9 flex-wrap items-center gap-x-1 text-sm text-suave">
          <select
            aria-label="Velocidade do bloco"
            value={bloco.velocidade}
            onChange={(e) => acoes.mudar(bloco.id, { velocidade: Number(e.target.value) })}
            className="mr-2 h-8 rounded-lg border border-linha bg-painel px-1.5 text-tinta"
          >
            {[...new Set([...RITMOS, bloco.velocidade])].sort().map((r) => (
              <option key={r} value={r}>
                {r.toLocaleString("pt-BR")}x
              </option>
            ))}
          </select>
          <span className="flex opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:opacity-100">
            <BotaoIcone rotulo="Subir bloco" disabled={primeiro} onClick={() => acoes.mover(bloco.id, -1)}>
              <ArrowUp />
            </BotaoIcone>
            <BotaoIcone rotulo="Descer bloco" disabled={ultimo} onClick={() => acoes.mover(bloco.id, 1)}>
              <ArrowDown />
            </BotaoIcone>
            <BotaoIcone rotulo="Novo bloco abaixo" onClick={() => acoes.inserir(bloco.id)}>
              <Plus />
            </BotaoIcone>
            <BotaoIcone rotulo="Apagar bloco" disabled={primeiro && ultimo} onClick={() => acoes.apagar(bloco.id)}>
              <Trash2 />
            </BotaoIcone>
          </span>
        </div>
      </div>
      <div className="flex items-start gap-2">
        <span className={`max-w-40 pt-2.5 text-right text-sm ${fala?.estado === "erro" ? "text-erro" : "text-suave"}`}>{situacao}</span>
        {atualizada && fala ? (
          <BotaoTocar faixa={faixaDaFala(fala, projeto)} rotulo="bloco" />
        ) : (
          <button
            type="button"
            onClick={() => acoes.gerar([bloco.id])}
            disabled={!bloco.texto.trim() || gerando}
            aria-label="Gerar bloco"
            title="Gerar bloco"
            className="grid size-10 shrink-0 place-items-center rounded-full bg-(--voz) text-(--sobre-voz) disabled:opacity-35"
          >
            <RefreshCw className="size-4" />
          </button>
        )}
      </div>
      {trocando && <JanelaDeVozes atual={bloco.voz} aoEscolher={(nova) => acoes.mudar(bloco.id, { voz: nova })} aoFechar={() => setTrocando(false)} />}
    </li>
  );
});
