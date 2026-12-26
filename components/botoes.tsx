import type { ComponentProps } from "react";

const ESTILOS = {
  principal: "bg-tinta text-fundo hover:opacity-85",
  voz: "bg-(--voz) text-(--sobre-voz) hover:brightness-110",
  comum: "border border-linha bg-painel hover:bg-campo",
  leve: "hover:bg-campo",
  perigo: "border border-erro/40 text-erro hover:bg-erro/10",
};

export function estiloDeBotao(estilo: keyof typeof ESTILOS = "comum") {
  return `inline-flex h-10 shrink-0 items-center justify-center gap-2 rounded-lg px-4 text-sm font-medium whitespace-nowrap disabled:opacity-45 disabled:pointer-events-none [&_svg]:size-4 ${ESTILOS[estilo]}`;
}

export function Botao({ estilo, className = "", ...resto }: ComponentProps<"button"> & { estilo?: keyof typeof ESTILOS }) {
  return <button type="button" {...resto} className={`${estiloDeBotao(estilo)} ${className}`} />;
}

export function BotaoIcone({ rotulo, className = "", ...resto }: ComponentProps<"button"> & { rotulo: string }) {
  return (
    <button
      type="button"
      aria-label={rotulo}
      title={rotulo}
      {...resto}
      className={`grid size-9 shrink-0 place-items-center rounded-lg text-suave hover:bg-campo hover:text-tinta disabled:pointer-events-none disabled:opacity-35 [&_svg]:size-4.5 ${className}`}
    />
  );
}
