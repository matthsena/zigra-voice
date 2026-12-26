"use client";

import { Check, ChevronDown, Search } from "lucide-react";
import { useState } from "react";
import { useVozes, type Voz } from "@/lib/api";
import { descricao } from "@/lib/formato";
import { estiloDeCampo } from "./campos";
import { Janela } from "./janela";
import { corDaVoz, Selo } from "./selo";
import { BotaoTocar, faixaDaAmostra } from "./tocador";

export const FILTROS = {
  todas: { nome: "Todas", serve: () => true },
  minhas: { nome: "Minhas", serve: (v: Voz) => v.tipo !== "pronta" },
  portugues: { nome: "Português", serve: (v: Voz) => v.origem === "Português" || v.origem === null },
  femininas: { nome: "Femininas", serve: (v: Voz) => v.genero === "feminina" },
  masculinas: { nome: "Masculinas", serve: (v: Voz) => v.genero === "masculina" },
};

const simples = (texto: string) => texto.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export function filtrar(vozes: Voz[], filtro: keyof typeof FILTROS, busca: string) {
  const procurado = simples(busca.trim());
  return vozes.filter((v) => FILTROS[filtro].serve(v) && simples(`${v.nome} ${v.id} ${descricao(v)}`).includes(procurado));
}

export function Filtros({ filtro, aoMudar }: { filtro: keyof typeof FILTROS; aoMudar: (filtro: keyof typeof FILTROS) => void }) {
  return (
    <div className="flex flex-wrap gap-1.5" role="group" aria-label="Filtrar vozes">
      {(Object.keys(FILTROS) as (keyof typeof FILTROS)[]).map((id) => (
        <button
          key={id}
          type="button"
          aria-pressed={filtro === id}
          onClick={() => aoMudar(id)}
          className="h-8 rounded-full border border-linha px-3 text-sm hover:bg-campo aria-pressed:border-tinta aria-pressed:bg-tinta aria-pressed:text-fundo"
        >
          {FILTROS[id].nome}
        </button>
      ))}
    </div>
  );
}

export function Busca({ valor, aoMudar, rotulo }: { valor: string; aoMudar: (texto: string) => void; rotulo: string }) {
  return (
    <label className="relative block min-w-0 flex-1">
      <span className="sr-only">{rotulo}</span>
      <Search className="pointer-events-none absolute top-3 left-3 size-4 text-suave" />
      <input
        type="search"
        value={valor}
        onChange={(e) => aoMudar(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && e.preventDefault()} // a busca pode estar dentro de um formulário
        placeholder={rotulo}
        className={`${estiloDeCampo} pl-9`}
      />
    </label>
  );
}

export function JanelaDeVozes({
  atual,
  aoEscolher,
  aoFechar,
  soSimples = false,
}: {
  atual: string;
  aoEscolher: (voz: string) => void;
  aoFechar: () => void;
  /** Esconde misturas prontas: elas não entram dentro de outra mistura. */
  soSimples?: boolean;
}) {
  const { vozes } = useVozes();
  const [filtro, setFiltro] = useState<keyof typeof FILTROS>("todas");
  const [busca, setBusca] = useState("");
  const achadas = filtrar(vozes, filtro, busca).filter((v) => !soSimples || !v.id.includes("+"));
  return (
    <Janela titulo="Escolher voz" aoFechar={aoFechar} larga>
      <div className="space-y-3 border-b border-linha px-5 pb-4">
        <Busca valor={busca} aoMudar={setBusca} rotulo="Buscar por nome ou idioma" />
        <Filtros filtro={filtro} aoMudar={setFiltro} />
      </div>
      <ul className="min-h-60 overflow-y-auto p-2">
        {achadas.map((voz) => (
          <li key={voz.id} style={corDaVoz(voz.assinatura)} className="flex items-center gap-1 rounded-xl pr-2 hover:bg-campo">
            <button
              type="button"
              onClick={() => {
                aoEscolher(voz.id);
                aoFechar();
              }}
              aria-current={voz.id === atual || undefined}
              className="flex min-w-0 flex-1 items-center gap-3 rounded-xl p-2 text-left"
            >
              <Selo assinatura={voz.assinatura} className="size-10" />
              <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{voz.nome}</span>
                <span className="block truncate text-sm text-suave">{descricao(voz)}</span>
              </span>
              {voz.id === atual && <Check className="size-5 text-(--voz)" aria-label="Voz atual" />}
            </button>
            <BotaoTocar faixa={faixaDaAmostra(voz)} rotulo={`amostra de ${voz.nome}`} className="size-9" />
          </li>
        ))}
        {!achadas.length && <li className="p-6 text-center text-suave">Nenhuma voz com esse nome.</li>}
      </ul>
    </Janela>
  );
}

export function EscolherVoz({ valor, aoMudar }: { valor: string; aoMudar: (voz: string) => void }) {
  const [aberta, setAberta] = useState(false);
  const { achar, carregando } = useVozes();
  const voz = achar(valor);
  return (
    <>
      <button
        type="button"
        onClick={() => setAberta(true)}
        className="flex w-full items-center gap-3 rounded-xl border border-linha bg-painel p-3 text-left hover:border-(--voz)"
      >
        <Selo assinatura={voz.assinatura} className="size-14" />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-semibold">{carregando ? "Carregando vozes" : voz.nome}</span>
          <span className="block truncate text-sm text-suave">{carregando ? "Um instante" : descricao(voz)}</span>
        </span>
        <ChevronDown className="size-5 text-suave" aria-label="Trocar voz" />
      </button>
      {aberta && <JanelaDeVozes atual={valor} aoEscolher={aoMudar} aoFechar={() => setAberta(false)} />}
    </>
  );
}
