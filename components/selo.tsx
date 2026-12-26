import type { CSSProperties } from "react";
import { contorno, matiz } from "@/lib/desenho";

/** O retrato de uma voz. Vozes parecidas têm desenhos parecidos. */
export function Selo({ assinatura, className = "size-10" }: { assinatura: number[]; className?: string }) {
  const numeros = assinatura.length ? assinatura : Array<number>(24).fill(0);
  return (
    <svg viewBox="0 0 100 100" className={`shrink-0 ${className}`} style={corDaVoz(numeros)} aria-hidden>
      <path d={contorno(numeros.slice(0, 13), 49, 0.26)} fill="oklch(0.7 0.15 var(--matiz))" />
      <path d={contorno(numeros.slice(8, 21), 33, 0.3)} fill="oklch(0.86 0.11 calc(var(--matiz) + 38))" />
      <path d={contorno(numeros.slice(14, 24), 15, 0.34)} fill="oklch(0.36 0.1 var(--matiz))" />
    </svg>
  );
}

export const corDaVoz = (assinatura: number[]) => ({ "--matiz": matiz(assinatura) }) as CSSProperties;
