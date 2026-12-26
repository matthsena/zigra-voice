"use client";

import { PencilLine, Trash2 } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { mensagem, pedir, useVozes, type Fala } from "@/lib/api";
import { hora, relogio } from "@/lib/formato";
import { guardar, lerGuardado } from "@/lib/guardado";
import { Baixar } from "./baixar";
import { BotaoIcone } from "./botoes";
import { Confirmar } from "./janela";
import { corDaVoz, Selo } from "./selo";
import { BotaoTocar, faixaDaFala, useTocador } from "./tocador";

export function ItemDeFala({ fala, aoApagar }: { fala: Fala; aoApagar: () => void }) {
  const [confirmando, setConfirmando] = useState<"apagar" | "trocar" | null>(null);
  const [problema, setProblema] = useState("");
  const { achar } = useVozes();
  const { fechar } = useTocador();
  const rota = useRouter();
  const voz = achar(fala.voz);

  async function apagar() {
    try {
      fechar(fala.id);
      await pedir(`/geracoes/${fala.id}`, { metodo: "DELETE" });
      if (lerGuardado("gerado") === fala.texto) guardar("gerado", "");
      aoApagar();
    } catch (erro) {
      setProblema(mensagem(erro));
    }
  }

  function pedirParaUsar() {
    const rascunho = lerGuardado("texto");
    const perderia = rascunho.trim() && rascunho !== fala.texto && rascunho !== lerGuardado("gerado");
    if (perderia) setConfirmando("trocar");
    else usarDeNovo();
  }

  function usarDeNovo() {
    guardar("texto", fala.texto);
    guardar("gerado", fala.texto);
    guardar("voz", fala.voz);
    guardar("velocidade", String(fala.velocidade));
    guardar("idioma", fala.idioma);
    rota.push("/");
    window.scrollTo({ top: 0 });
  }

  return (
    <li style={corDaVoz(voz.assinatura)} className="flex flex-wrap items-center gap-x-3 gap-y-1 py-3 sm:flex-nowrap">
      <BotaoTocar faixa={faixaDaFala(fala)} rotulo={`fala: ${fala.texto.slice(0, 60)}`} />
      <div className="min-w-0 flex-1 basis-40">
        <p className="truncate">{fala.texto}</p>
        <p className="flex items-center gap-1.5 text-sm text-suave">
          <Selo assinatura={voz.assinatura} className="size-4" />
          <span className="truncate">{fala.voz_nome}</span>
          <span className="shrink-0">
            {hora(fala.criada)}, {fala.estado === "gerando" ? "criando" : relogio(fala.duracao)}
          </span>
        </p>
        {problema && <p className="text-sm text-erro">{problema}</p>}
      </div>
      <div className="flex">
        <BotaoIcone rotulo="Usar este texto de novo" onClick={pedirParaUsar}>
          <PencilLine />
        </BotaoIcone>
        {fala.estado === "pronta" && <Baixar id={fala.id} />}
        <BotaoIcone rotulo="Apagar fala" onClick={() => setConfirmando("apagar")}>
          <Trash2 />
        </BotaoIcone>
      </div>
      {confirmando === "apagar" && (
        <Confirmar titulo="Apagar esta fala?" acao="Apagar" aoConfirmar={apagar} aoFechar={() => setConfirmando(null)}>
          O áudio e o texto saem do histórico de vez.
        </Confirmar>
      )}
      {confirmando === "trocar" && (
        <Confirmar titulo="Trocar o texto que você escreveu?" acao="Trocar texto" aoConfirmar={usarDeNovo} aoFechar={() => setConfirmando(null)}>
          O texto que está em Texto para fala ainda não virou áudio e vai ser substituído por este.
        </Confirmar>
      )}
    </li>
  );
}
