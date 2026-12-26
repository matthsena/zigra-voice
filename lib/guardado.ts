import { useCallback, useSyncExternalStore } from "react";

const ouvintes = new Set<() => void>();

function assinar(avisar: () => void) {
  ouvintes.add(avisar);
  window.addEventListener("storage", avisar);
  return () => {
    ouvintes.delete(avisar);
    window.removeEventListener("storage", avisar);
  };
}

export function guardar(chave: string, valor: string) {
  localStorage.setItem(`super-voz:${chave}`, valor);
  ouvintes.forEach((avisar) => avisar());
}

export const lerGuardado = (chave: string) => localStorage.getItem(`super-voz:${chave}`) ?? "";

/** Um valor que continua lá quando a página é recarregada. */
export function useGuardado(chave: string, padrao: string): [string, (valor: string) => void] {
  const valor = useSyncExternalStore(
    assinar,
    () => localStorage.getItem(`super-voz:${chave}`) ?? padrao,
    () => padrao,
  );
  return [valor, useCallback((novo: string) => guardar(chave, novo), [chave])];
}
