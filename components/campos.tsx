import type { ComponentProps, CSSProperties } from "react";
import { IDIOMAS } from "@/lib/api";

export const estiloDeCampo = "h-10 w-full rounded-lg border border-linha bg-painel px-3 text-sm placeholder:text-suave";

export function Deslizante({
  rotulo,
  mostrar,
  valor,
  minimo,
  maximo,
  passo,
  aoMudar,
  esconderRotulo = false,
}: {
  rotulo: string;
  mostrar: string;
  valor: number;
  minimo: number;
  maximo: number;
  passo: number;
  aoMudar: (valor: number) => void;
  esconderRotulo?: boolean;
}) {
  const parte = `${((valor - minimo) / (maximo - minimo)) * 100}%`;
  return (
    <label className="block">
      <span className={esconderRotulo ? "sr-only" : "mb-1 flex justify-between text-sm"}>
        <span className="font-medium">{rotulo}</span>
        <span className="text-suave">{mostrar}</span>
      </span>
      <input
        type="range"
        min={minimo}
        max={maximo}
        step={passo}
        value={valor}
        aria-valuetext={mostrar}
        onChange={(e) => aoMudar(Number(e.target.value))}
        style={{ "--parte": parte } as CSSProperties}
        className="faixa-deslizante"
      />
    </label>
  );
}

export function EscolherIdioma({ valor, aoMudar, ...resto }: { valor: string; aoMudar: (idioma: string) => void } & Omit<ComponentProps<"select">, "value" | "onChange">) {
  return (
    <select {...resto} value={valor} onChange={(e) => aoMudar(e.target.value)} className={estiloDeCampo}>
      {Object.entries(IDIOMAS).map(([id, nome]) => (
        <option key={id} value={id}>
          {nome}
        </option>
      ))}
    </select>
  );
}

export function Problema({ children }: { children: React.ReactNode }) {
  return children ? (
    <p role="alert" className="rounded-lg bg-erro/10 px-3 py-2 text-sm text-erro">
      {children}
    </p>
  ) : null;
}

export function Titulo({ children, ajuda, acoes }: { children: React.ReactNode; ajuda?: React.ReactNode; acoes?: React.ReactNode }) {
  return (
    <header className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">{children}</h1>
        {ajuda && <p className="mt-1 max-w-prose text-suave">{ajuda}</p>}
      </div>
      {acoes && <div className="flex flex-wrap gap-2">{acoes}</div>}
    </header>
  );
}
