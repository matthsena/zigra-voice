import type { Voz } from "./api";

/** 75 -> "1:15" */
export function relogio(segundos: number): string {
  const s = Math.max(0, Math.round(segundos || 0));
  const horas = Math.floor(s / 3600);
  const minutos = Math.floor((s % 3600) / 60);
  const resto = String(s % 60).padStart(2, "0");
  return horas ? `${horas}:${String(minutos).padStart(2, "0")}:${resto}` : `${minutos}:${resto}`;
}

export const numero = (n: number) => n.toLocaleString("pt-BR");

/** A Kokoro fala perto de 16 letras por segundo em português (medido, contando espaços). */
export const duracaoProvavel = (letras: number, velocidade: number) => letras / 16 / velocidade;

export function descricao(voz: Voz): string {
  if (voz.tipo === "clonada") return "Voz clonada";
  if (voz.partes) return `Mistura de ${voz.partes.length} vozes`;
  if (!voz.origem) return "Voz que não está mais na lista";
  return `${voz.origem}, ${voz.genero}`;
}

export function dia(segundos: number): string {
  const data = new Date(segundos * 1000);
  const meiaNoite = new Date().setHours(0, 0, 0, 0);
  if (data.getTime() >= meiaNoite) return "Hoje";
  if (data.getTime() >= meiaNoite - 86_400_000) return "Ontem";
  return data.toLocaleDateString("pt-BR", { day: "numeric", month: "long", year: "numeric" });
}

export const hora = (segundos: number) => new Date(segundos * 1000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
