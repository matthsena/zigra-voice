"use client";

import { Download } from "lucide-react";
import { useRef } from "react";
import { enderecoParaBaixar } from "@/lib/api";

export function Baixar({ id, paraCima = false }: { id: string; paraCima?: boolean }) {
  return <MenuDeFormato endereco={(formato) => enderecoParaBaixar(id, formato)} paraCima={paraCima} />;
}

export function MenuDeFormato({
  endereco,
  paraCima = false,
  children,
}: {
  endereco: (formato: "mp3" | "wav") => string;
  paraCima?: boolean;
  children?: React.ReactNode;
}) {
  const menu = useRef<HTMLDetailsElement>(null);
  const fechar = () => menu.current?.removeAttribute("open");
  return (
    <details
      ref={menu}
      className="relative"
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && fechar()}
      onKeyDown={(e) => e.key === "Escape" && fechar()}
    >
      <summary
        aria-label="Baixar"
        title="Baixar"
        className={
          children
            ? "inline-flex h-10 items-center gap-2 rounded-lg border border-linha bg-painel px-4 text-sm font-medium hover:bg-campo [&_svg]:size-4"
            : "grid size-9 place-items-center rounded-lg text-suave hover:bg-campo hover:text-tinta [&_svg]:size-4.5"
        }
      >
        {children ?? <Download />}
      </summary>
      <div
        className={`absolute right-0 z-30 w-52 overflow-hidden rounded-lg border border-linha bg-painel py-1 shadow-lg shadow-black/10 ${paraCima ? "bottom-full mb-2" : "top-full mt-1"}`}
      >
        <a href={endereco("mp3")} download onClick={fechar} className="block px-3 py-2 text-sm hover:bg-campo">
          MP3 <span className="text-suave">(arquivo menor)</span>
        </a>
        <a href={endereco("wav")} download onClick={fechar} className="block px-3 py-2 text-sm hover:bg-campo">
          WAV <span className="text-suave">(para editar)</span>
        </a>
      </div>
    </details>
  );
}
