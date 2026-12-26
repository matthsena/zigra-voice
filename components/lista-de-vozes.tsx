"use client";

import { Mic, SlidersHorizontal, Trash2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { enderecoDaGravacao, mensagem, pedir, useVozes, VOZ_PADRAO, type Voz } from "@/lib/api";
import { descricao } from "@/lib/formato";
import { guardar, useGuardado } from "@/lib/guardado";
import { Botao, BotaoIcone, estiloDeBotao } from "./botoes";
import { Problema, Titulo } from "./campos";
import { Busca, filtrar, Filtros, FILTROS } from "./escolher-voz";
import { Confirmar } from "./janela";
import { corDaVoz, Selo } from "./selo";
import { BotaoTocar, faixaDaAmostra, useTocador } from "./tocador";

export function ListaDeVozes() {
  const { vozes, erro, carregando, atualizar } = useVozes();
  const [filtro, setFiltro] = useState<keyof typeof FILTROS>("todas");
  const [busca, setBusca] = useState("");
  const [apagando, setApagando] = useState<Voz | null>(null);
  const [problema, setProblema] = useState("");
  const { fechar } = useTocador();
  const achadas = filtrar(vozes, filtro, busca);

  async function apagar(voz: Voz) {
    try {
      fechar(`amostra:${voz.id}`);
      fechar(`gravacao:${voz.id}`);
      await pedir(`/vozes?voz=${encodeURIComponent(voz.id)}`, { metodo: "DELETE" });
      if (localStorage.getItem("super-voz:voz") === voz.id) guardar("voz", VOZ_PADRAO);
      await atualizar();
    } catch (e) {
      setProblema(mensagem(e));
    }
  }

  return (
    <>
      <Titulo
        ajuda="Toda voz fala português, mas as de outros idiomas têm sotaque. O desenho e a cor de cada uma saem dos números que formam a voz."
        acoes={
          <>
            <Link href="/misturar" className={estiloDeBotao()}>
              <SlidersHorizontal /> Misturar
            </Link>
            <Link href="/clonar" className={estiloDeBotao("principal")}>
              <Mic /> Clonar voz
            </Link>
          </>
        }
      >
        Vozes
      </Titulo>
      <div className="mb-6 flex flex-col gap-3 lg:flex-row lg:items-center">
        <Busca valor={busca} aoMudar={setBusca} rotulo="Buscar por nome ou idioma" />
        <Filtros filtro={filtro} aoMudar={setFiltro} />
      </div>
      <Problema>{problema || (erro && mensagem(erro))}</Problema>
      <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
        {achadas.map((voz) => (
          <Cartao key={voz.id} voz={voz} aoApagar={voz.tipo === "pronta" ? undefined : () => setApagando(voz)} />
        ))}
      </ul>
      {!achadas.length && !carregando && !erro && (
        <p className="py-16 text-center text-suave">{filtro === "minhas" && !busca ? "Você ainda não criou nenhuma voz. Clone ou misture uma para começar." : "Nenhuma voz com esse nome."}</p>
      )}
      {apagando && (
        <Confirmar titulo={`Apagar a voz ${apagando.nome}?`} acao="Apagar voz" aoConfirmar={() => apagar(apagando)} aoFechar={() => setApagando(null)}>
          Ela também some do assistente Super Fone, que usa a mesma pasta de vozes. As falas já geradas continuam no histórico.
        </Confirmar>
      )}
    </>
  );
}

function Cartao({ voz, aoApagar }: { voz: Voz; aoApagar?: () => void }) {
  const [atual] = useGuardado("voz", VOZ_PADRAO);
  const rota = useRouter();
  const { tocar } = useTocador();
  const emUso = atual === voz.id;
  return (
    <li style={corDaVoz(voz.assinatura)} className="flex min-w-0 flex-col rounded-2xl border border-linha bg-painel p-4">
      <div className="flex items-center gap-3">
        <Selo assinatura={voz.assinatura} className="size-16" />
        <div className="min-w-0 flex-1">
          <h2 className="truncate font-semibold">{voz.nome}</h2>
          <p className="truncate text-sm text-suave">{descricao(voz)}</p>
          {voz.nota && (
            <p className="text-sm text-suave" title="Nota dada pelos autores da Kokoro no idioma de origem">
              Nota {voz.nota}
            </p>
          )}
        </div>
        <BotaoTocar faixa={faixaDaAmostra(voz)} rotulo={`amostra de ${voz.nome}`} />
      </div>
      <div className="mt-3 flex items-center gap-2">
        <Botao
          onClick={() => {
            guardar("voz", voz.id);
            rota.push("/");
          }}
          className="h-9 flex-1"
        >
          {emUso ? "Voz em uso" : "Usar voz"}
        </Botao>
        {voz.tem_gravacao && (
          <Botao
            estilo="leve"
            className="h-9 px-3"
            onClick={() => tocar({ chave: `gravacao:${voz.id}`, titulo: "Gravação original", voz: voz.id, endereco: enderecoDaGravacao(voz) })}
          >
            Ouvir original
          </Botao>
        )}
        {aoApagar && (
          <BotaoIcone rotulo={`Apagar ${voz.nome}`} onClick={aoApagar}>
            <Trash2 />
          </BotaoIcone>
        )}
      </div>
    </li>
  );
}
