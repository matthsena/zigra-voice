"use client";

import { AudioLines, BookOpenText, Clock, Code, Library, Mic, SlidersHorizontal } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { Suspense } from "react";
import { useMotor, useVozes, VOZ_PADRAO } from "@/lib/api";
import { useGuardado } from "@/lib/guardado";
import { Selo } from "./selo";

const PAGINAS = [
  { href: "/", nome: "Texto para fala", Icone: AudioLines },
  { href: "/estudio", nome: "Estúdio", Icone: BookOpenText },
  { href: "/vozes", nome: "Vozes", Icone: Library },
  { href: "/clonar", nome: "Clonar voz", Icone: Mic },
  { href: "/misturar", nome: "Misturar vozes", Icone: SlidersHorizontal },
  { href: "/historico", nome: "Histórico", Icone: Clock },
  { href: "/api-local", nome: "API", Icone: Code },
];

export function Menu() {
  const { achar } = useVozes();
  const [voz] = useGuardado("voz", VOZ_PADRAO);
  return (
    <aside className="border-b border-linha bg-painel md:fixed md:inset-y-0 md:left-0 md:flex md:w-60 md:flex-col md:border-r md:border-b-0">
      <Link href="/" className="flex items-center gap-2.5 px-4 pt-4 pb-2 md:px-5 md:pt-6 md:pb-5">
        <Selo assinatura={achar(voz).assinatura} className="size-8" />
        <span className="text-lg font-bold tracking-tight">Super Voz</span>
      </Link>
      <Suspense fallback={<Paginas caminho="" />}>
        <PaginasComAtual />
      </Suspense>
      <EstadoDoMotor />
    </aside>
  );
}

const PaginasComAtual = () => <Paginas caminho={usePathname()} />;

function Paginas({ caminho }: { caminho: string }) {
  return (
    <nav aria-label="Principal" className="flex gap-1 overflow-x-auto px-3 pb-3 md:flex-col md:pb-0">
      {PAGINAS.map(({ href, nome, Icone }) => {
        const aqui = href === "/" ? caminho === "/" : caminho.startsWith(href);
        return (
          <Link
            key={href}
            href={href}
            aria-current={aqui ? "page" : undefined}
            className="flex h-10 shrink-0 items-center gap-3 rounded-lg px-3 text-sm text-suave hover:bg-campo hover:text-tinta aria-[current=page]:bg-campo aria-[current=page]:font-medium aria-[current=page]:text-tinta"
          >
            <Icone className="size-4.5" />
            {nome}
          </Link>
        );
      })}
    </nav>
  );
}

function EstadoDoMotor() {
  const { pronta, na_placa, erro, desligado } = useMotor();
  const [cor, texto] = desligado
    ? ["bg-erro", "Motor desligado. Rode ./iniciar.sh"]
    : erro
      ? ["bg-erro", erro]
      : !pronta
        ? ["bg-suave", "Abrindo a Kokoro"]
        : na_placa
          ? ["bg-[oklch(0.68_0.16_155)]", "Kokoro na placa de vídeo"]
          : ["bg-[oklch(0.75_0.15_80)]", "Kokoro no processador, mais lenta"];
  return (
    <p role="status" className="mt-auto flex items-baseline gap-2 px-4 pb-3 text-sm text-suave md:border-t md:border-linha md:px-5 md:py-4">
      <span className={`size-2 shrink-0 rounded-full ${cor}`} />
      <span className="min-w-0 wrap-anywhere">{texto}</span>
    </p>
  );
}
