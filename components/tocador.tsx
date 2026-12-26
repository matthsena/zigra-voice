"use client";

import { Pause, Play, RotateCcw, RotateCw, X } from "lucide-react";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { enderecoDaAmostra, useFala, useVozes, type Fala, type Voz } from "@/lib/api";
import { duracaoProvavel, relogio } from "@/lib/formato";
import { Baixar } from "./baixar";
import { BotaoIcone } from "./botoes";
import { corDaVoz, Selo } from "./selo";

export type Faixa = {
  /** Identifica quem está tocando, para o botão certo virar "pausar". */
  chave: string;
  titulo: string;
  voz: string;
  endereco: string;
  /** Presente quando é uma fala gerada, e não uma amostra. */
  fala?: string;
  projeto?: string;
  aoVivo?: boolean;
};

type Tocador = {
  faixa: Faixa | null;
  tocando: boolean;
  tocar: (faixas: Faixa | Faixa[]) => void;
  alternar: () => void;
  irPara: (segundos: number) => void;
  /** Sem nada, fecha sempre; com a chave de uma faixa ou o id de um projeto, só se for o que está no ar. */
  fechar: (oque?: string) => void;
};

const Contexto = createContext<Tocador | null>(null);

export function useTocador() {
  const tocador = useContext(Contexto);
  if (!tocador) throw new Error("Falta o ProvedorDoTocador");
  return tocador;
}

const enderecoPronto = (id: string) => `/api/geracoes/${id}/audio`;

export const faixaDaFala = (fala: Pick<Fala, "id" | "texto" | "voz" | "estado">, projeto?: string): Faixa => ({
  chave: fala.id,
  titulo: fala.texto.slice(0, 200),
  voz: fala.voz,
  fala: fala.id,
  projeto,
  aoVivo: fala.estado === "gerando",
  endereco: fala.estado === "gerando" ? `/api/geracoes/${fala.id}/ao-vivo` : enderecoPronto(fala.id),
});

export const faixaDaAmostra = (voz: Voz): Faixa => ({
  chave: `amostra:${voz.id}`,
  titulo: `Amostra de ${voz.nome}`,
  voz: voz.id,
  endereco: enderecoDaAmostra(voz),
});

export function ProvedorDoTocador({ children }: { children: React.ReactNode }) {
  const audio = useRef<HTMLAudioElement>(null);
  const [fila, setFila] = useState<Faixa[]>([]);
  const [tocando, setTocando] = useState(false);
  const [falhou, setFalhou] = useState(false);
  const faixa = fila[0] ?? null;

  const tocar = useCallback((faixas: Faixa | Faixa[]) => {
    const nova = Array.isArray(faixas) ? faixas : [faixas];
    setFila(nova);
    setFalhou(false);
    const som = audio.current;
    if (!som || !nova[0]) return;
    som.src = nova[0].endereco;
    som.play().catch(() => {}); // trocar de faixa interrompe o play anterior; erros de verdade chegam em onError
  }, []);

  const valor = useMemo<Tocador>(
    () => ({
      faixa,
      tocando,
      tocar,
      alternar: () => {
        const som = audio.current;
        if (!som || !faixa) return;
        if (som.error) return tocar(fila); // falhou antes: tenta de novo do começo
        if (!som.paused) return som.pause();
        // O som ao vivo não volta ao começo; o arquivo pronto, sim.
        if (som.ended && faixa.aoVivo && faixa.fala) som.src = enderecoPronto(faixa.fala);
        som.play().catch(() => {});
      },
      irPara: (segundos) => {
        const som = audio.current;
        if (!som || !faixa) return;
        // O som ao vivo não deixa pular; depois de pronto, o arquivo assume.
        if (faixa.fala && som.src.endsWith("/ao-vivo")) {
          const tocava = !som.paused;
          som.src = enderecoPronto(faixa.fala);
          som.currentTime = segundos;
          if (tocava) som.play().catch(() => {});
        } else {
          som.currentTime = segundos;
        }
      },
      fechar: (oque) => {
        if (oque && faixa?.chave !== oque && faixa?.projeto !== oque) return;
        audio.current?.pause();
        audio.current?.removeAttribute("src");
        setFila([]);
      },
    }),
    [faixa, fila, tocando, tocar],
  );

  return (
    <Contexto value={valor}>
      {children}
      <audio
        ref={audio}
        onPlaying={() => setTocando(true)}
        onPause={() => setTocando(false)}
        onEnded={() => {
          setTocando(false);
          if (fila.length > 1) tocar(fila.slice(1));
        }}
        onError={() => {
          setTocando(false);
          if (faixa) setFalhou(true);
        }}
      />
      {faixa && <Barra key={faixa.chave} faixa={faixa} audio={audio} falhou={falhou} />}
    </Contexto>
  );
}

function Barra({ faixa, audio, falhou }: { faixa: Faixa; audio: RefObject<HTMLAudioElement | null>; falhou: boolean }) {
  const { tocando, alternar, irPara, fechar } = useTocador();
  const { achar } = useVozes();
  const fala = useFala(faixa.fala);
  const [tempo, setTempo] = useState(0);
  const [duracaoDoSom, setDuracaoDoSom] = useState(0);
  const voz = achar(faixa.voz);
  const gerando = fala?.estado === "gerando";

  useEffect(() => {
    let quadro = 0;
    const olhar = () => {
      const som = audio.current;
      if (som) {
        setTempo(som.currentTime);
        setDuracaoDoSom(Number.isFinite(som.duration) ? som.duration : 0);
      }
      quadro = requestAnimationFrame(olhar);
    };
    olhar();
    return () => cancelAnimationFrame(quadro);
  }, [audio]);

  // Enquanto a fala é criada, a onda cresce até o tamanho que ela deve ter.
  const provavel = fala ? duracaoProvavel(fala.texto.length, fala.velocidade) : 0;
  const total = gerando ? Math.max(provavel, fala.duracao * 1.02) : fala?.duracao || duracaoDoSom;
  const podePular = !gerando && total > 0;

  const pular = (segundos: number) => irPara(Math.min(Math.max(0, segundos), total));

  const problema = fala?.estado === "erro" ? fala.erro : falhou ? "Não consegui tocar este áudio." : "";

  return (
    <section
      aria-label="Tocador"
      style={corDaVoz(voz.assinatura)}
      className="fixed inset-x-0 bottom-0 z-20 grid grid-cols-[auto_1fr_auto] items-center gap-x-4 gap-y-2 border-t border-linha bg-painel px-4 py-3 md:left-60 md:grid-cols-[auto_minmax(0,14rem)_1fr_auto] md:px-6"
    >
      <button
        onClick={alternar}
        aria-label={tocando ? "Pausar" : "Tocar"}
        className="grid size-11 place-items-center rounded-full bg-(--voz) text-(--sobre-voz)"
      >
        {tocando ? <Pause className="size-5" fill="currentColor" /> : <Play className="size-5 translate-x-px" fill="currentColor" />}
      </button>
      <div className="flex min-w-0 items-center gap-3">
        <Selo assinatura={voz.assinatura} className="size-9" />
        <div className="min-w-0">
          <p className="truncate text-sm font-medium">{voz.nome}</p>
          <p className="truncate text-sm text-suave">{faixa.titulo}</p>
        </div>
      </div>
      <div className="col-span-3 flex min-w-0 items-center gap-3 md:col-span-1 md:col-start-3 md:row-start-1">
        {podePular && (
          <BotaoIcone rotulo="Voltar 10 segundos" onClick={() => pular(tempo - 10)}>
            <RotateCcw />
          </BotaoIcone>
        )}
        <span className="w-10 text-right text-sm text-suave tabular-nums">{relogio(tempo)}</span>
        {problema ? (
          <p role="alert" className="flex-1 truncate text-sm text-erro">
            {problema}
          </p>
        ) : (
          <Onda
            picos={fala?.picos ?? []}
            criado={gerando ? fala.duracao / total : 1}
            ouvido={total ? Math.min(tempo / total, 1) : 0}
            aoEscolher={podePular ? (parte) => pular(parte * total) : undefined}
            segundos={tempo}
            total={total}
          />
        )}
        <span className="w-10 text-sm text-suave tabular-nums">{gerando ? "criando" : relogio(total)}</span>
        {podePular && (
          <BotaoIcone rotulo="Avançar 10 segundos" onClick={() => pular(tempo + 10)}>
            <RotateCw />
          </BotaoIcone>
        )}
      </div>
      <div className="col-start-3 row-start-1 flex items-center gap-1 md:col-start-4">
        {fala?.estado === "pronta" && <Baixar id={fala.id} paraCima />}
        <BotaoIcone rotulo="Fechar tocador" onClick={() => fechar()}>
          <X />
        </BotaoIcone>
      </div>
    </section>
  );
}

const BARRAS = 160;

/** O volume num ponto da fala (0 a 1), suavizado entre um pico e outro. */
function altura(picos: number[], parte: number): number {
  const lugar = parte * (picos.length - 1);
  const antes = Math.floor(lugar);
  const a = picos[antes] ?? 0;
  return a + ((picos[antes + 1] ?? a) - a) * (lugar - antes);
}

function Onda({
  picos,
  criado,
  ouvido,
  aoEscolher,
  segundos,
  total,
}: {
  picos: number[];
  criado: number;
  ouvido: number;
  aoEscolher?: (parte: number) => void;
  segundos: number;
  total: number;
}) {
  const cheias = Math.round(BARRAS * criado);
  return (
    <div className="relative h-9 min-w-0 flex-1 rounded has-focus-visible:outline-2 has-focus-visible:outline-(--voz)">
      <svg viewBox={`0 0 ${BARRAS} 36`} preserveAspectRatio="none" className="size-full" aria-hidden>
        {Array.from({ length: BARRAS }, (_, i) => {
          const pico = i < cheias ? altura(picos, i / Math.max(1, cheias - 1)) : 0;
          const alto = Math.max(2, pico * 34);
          return (
            <rect
              key={i}
              x={i + 0.2}
              width={0.6}
              y={18 - alto / 2}
              height={alto}
              fill={(i + 0.5) / BARRAS <= ouvido ? "var(--voz)" : "var(--linha)"}
              className={i < cheias ? "brightness-95" : ""}
            />
          );
        })}
      </svg>
      {aoEscolher && (
        <input
          type="range"
          aria-label="Posição na fala"
          aria-valuetext={`${relogio(segundos)} de ${relogio(total)}`}
          min={0}
          max={1000}
          value={Math.round(ouvido * 1000)}
          onChange={(e) => aoEscolher(Number(e.target.value) / 1000)}
          className="absolute inset-0 size-full cursor-pointer opacity-0"
        />
      )}
    </div>
  );
}

/** Um botão de tocar que vira pausar quando a faixa dele está no ar. */
export function BotaoTocar({ faixa, rotulo, className = "size-10" }: { faixa: Faixa; rotulo: string; className?: string }) {
  const { faixa: atual, tocando, tocar, alternar } = useTocador();
  const eEsta = atual?.chave === faixa.chave;
  const soando = eEsta && tocando;
  return (
    <button
      type="button"
      onClick={() => (eEsta ? alternar() : tocar(faixa))}
      aria-label={`${soando ? "Pausar" : "Ouvir"} ${rotulo}`}
      className={`grid shrink-0 place-items-center rounded-full border border-linha bg-painel hover:border-(--voz) hover:text-(--voz) ${className}`}
    >
      {soando ? <Pause className="size-4" fill="currentColor" /> : <Play className="size-4 translate-x-px" fill="currentColor" />}
    </button>
  );
}
