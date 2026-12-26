"use client";

import { useDeferredValue, useState } from "react";
import useSWR from "swr";
import useSWRInfinite from "swr/infinite";
import { mensagem, pedir, type Fala } from "@/lib/api";
import { dia, numero, relogio } from "@/lib/formato";
import { Botao } from "./botoes";
import { Problema, Titulo } from "./campos";
import { Busca } from "./escolher-voz";
import { ItemDeFala } from "./item-de-fala";

const POR_VEZ = 30;

export function Historico() {
  const [busca, setBusca] = useState("");
  const procurado = useDeferredValue(busca.trim());
  const { data: totais, mutate: atualizarTotais } = useSWR("/totais", (c: string) => pedir<{ falas: number; letras: number; segundos: number }>(c));
  const { data, error, size, setSize, mutate, isLoading } = useSWRInfinite<Fala[]>(
    (_, anterior: Fala[] | null) => {
      if (anterior && anterior.length < POR_VEZ) return null;
      const antes = anterior ? `&antes=${anterior[anterior.length - 1].criada}` : "";
      return `/geracoes?limite=${POR_VEZ}&busca=${encodeURIComponent(procurado)}${antes}`;
    },
    (c: string) => pedir<Fala[]>(c),
    { keepPreviousData: true, refreshInterval: (d) => (d?.flat().some((f) => f.estado === "gerando") ? 700 : 0) },
  );
  const falas = data?.flat() ?? [];
  const dias = Map.groupBy(falas, (f) => dia(f.criada));
  const temMais = data?.at(-1)?.length === POR_VEZ;

  return (
    <>
      <Titulo ajuda={totais?.falas ? `${numero(totais.falas)} falas, ${numero(totais.letras)} letras e ${relogio(totais.segundos)} de áudio até agora.` : undefined}>Histórico</Titulo>
      <div className="mb-6 flex">
        <Busca valor={busca} aoMudar={setBusca} rotulo="Buscar por texto ou voz" />
      </div>
      <Problema>{error && mensagem(error)}</Problema>
      {[...dias].map(([nome, doDia]) => (
        <section key={nome} className="mb-8">
          <h2 className="mb-1 text-sm font-medium text-suave">{nome}</h2>
          <ul className="divide-y divide-linha border-y border-linha">
            {doDia.map((fala) => (
              <ItemDeFala
                key={fala.id}
                fala={fala}
                aoApagar={() => {
                  mutate();
                  atualizarTotais();
                }}
              />
            ))}
          </ul>
        </section>
      ))}
      {!falas.length && !isLoading && !error && (
        <p className="py-16 text-center text-suave">{procurado ? "Nenhuma fala com essas palavras." : "As falas que você gerar aparecem aqui."}</p>
      )}
      {temMais && (
        <div className="text-center">
          <Botao onClick={() => setSize(size + 1)}>Mostrar mais</Botao>
        </div>
      )}
    </>
  );
}
