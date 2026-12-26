"use client";

import { X } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { Botao, BotaoIcone } from "./botoes";

/** Uma janela por cima da página. Só existe enquanto está aberta. */
export function Janela({
  titulo,
  aoFechar,
  larga = false,
  children,
}: {
  titulo: string;
  aoFechar: () => void;
  larga?: boolean;
  children: React.ReactNode;
}) {
  const janela = useRef<HTMLDialogElement>(null);
  const apertouNoFundo = useRef(false);
  // Antes de sair da tela, e não depois: só assim o foco volta para o botão que abriu a janela.
  useLayoutEffect(() => {
    const dialogo = janela.current;
    dialogo?.showModal();
    return () => dialogo?.close();
  }, []);
  return (
    <dialog
      ref={janela}
      aria-label={titulo}
      onCancel={(e) => {
        // Também chega aqui o de outra janela aberta por cima, e o de quem desiste de escolher um arquivo.
        if (e.target !== e.currentTarget) return;
        e.preventDefault();
        aoFechar();
      }}
      // Quem seleciona um texto e solta o mouse fora da janela não quer fechá-la.
      onPointerDown={(e) => {
        apertouNoFundo.current = e.target === e.currentTarget;
      }}
      onClick={(e) => e.target === e.currentTarget && apertouNoFundo.current && aoFechar()}
      className={`w-[calc(100vw-2rem)] rounded-2xl border border-linha bg-painel p-0 shadow-2xl shadow-black/20 ${larga ? "max-w-2xl" : "max-w-md"}`}
    >
      <div className="flex max-h-[min(44rem,calc(100dvh-4rem))] flex-col">
        <header className="flex items-center justify-between py-3 pr-3 pl-5">
          <h2 className="text-lg font-semibold">{titulo}</h2>
          <BotaoIcone rotulo="Fechar" onClick={aoFechar}>
            <X />
          </BotaoIcone>
        </header>
        {children}
      </div>
    </dialog>
  );
}

export function Confirmar({
  titulo,
  acao,
  aoConfirmar,
  aoFechar,
  children,
}: {
  titulo: string;
  acao: string;
  aoConfirmar: () => void;
  aoFechar: () => void;
  children: React.ReactNode;
}) {
  return (
    <Janela titulo={titulo} aoFechar={aoFechar}>
      <div className="px-5 pb-5">
        <p className="text-suave">{children}</p>
        <div className="mt-5 flex justify-end gap-2">
          <Botao onClick={aoFechar}>Cancelar</Botao>
          <Botao
            estilo="perigo"
            onClick={() => {
              aoConfirmar();
              aoFechar();
            }}
          >
            {acao}
          </Botao>
        </div>
      </div>
    </Janela>
  );
}
