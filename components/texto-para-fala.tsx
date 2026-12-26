"use client";

import { FileUp, LoaderCircle, Timer } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import useSWR, { useSWRConfig } from "swr";
import { MAXIMO_DE_LETRAS, mensagem, pedir, useFala, useVozes, VOZ_PADRAO, type Fala } from "@/lib/api";
import { lerTexto } from "@/lib/arquivo";
import { duracaoProvavel, numero, relogio } from "@/lib/formato";
import { guardar, useGuardado } from "@/lib/guardado";
import { Botao } from "./botoes";
import { Deslizante, EscolherIdioma, Problema } from "./campos";
import { EscolherVoz } from "./escolher-voz";
import { ItemDeFala } from "./item-de-fala";
import { corDaVoz } from "./selo";
import { faixaDaFala, useTocador } from "./tocador";

const EXEMPLOS = {
  "Contar uma história":
    "O farol apagou às onze da noite, e ninguém na vila percebeu. Só dona Célia, que dormia pouco, viu a escuridão chegar pela janela.\n\nEla calçou as botas, pegou a lanterna e subiu o morro. [pausa 1s] Lá em cima, a porta estava aberta.",
  "Gravar um aviso": "Atenção, passageiros. O ônibus das 14h30 para o centro sai da plataforma 6. Tenham o bilhete em mãos na hora do embarque.",
  "Narrar um vídeo":
    "Você já reparou que o pão sempre cai com a manteiga para baixo? Não é azar. É física. E hoje eu vou mostrar por que a altura da sua mesa é a culpada.",
};

export function TextoParaFala() {
  const [texto, setTexto] = useGuardado("texto", "");
  const [voz, setVoz] = useGuardado("voz", VOZ_PADRAO);
  const [velocidade, setVelocidade] = useGuardado("velocidade", "1");
  const [idioma, setIdioma] = useGuardado("idioma", "pt-br");
  const [problema, setProblema] = useState("");
  const [enviando, setEnviando] = useState(false);
  const [ultima, setUltima] = useState<string | null>(null);
  const campo = useRef<HTMLTextAreaElement>(null);
  const { achar } = useVozes();
  const { tocar } = useTocador();
  const { mutate } = useSWRConfig();
  const fala = useFala(ultima);
  const gerando = enviando || fala?.estado === "gerando";
  const ritmo = Number(velocidade);

  // Este texto já está no histórico: trocá-lo por outro não perde nada.
  const pronto = fala?.estado === "pronta" ? fala.texto : "";
  useEffect(() => {
    if (pronto) guardar("gerado", pronto);
  }, [pronto]);

  async function gerar() {
    if (gerando || !texto.trim()) return;
    setEnviando(true);
    setProblema("");
    try {
      const nova = await pedir<Fala>("/geracoes", { corpo: { texto, voz, velocidade: ritmo, idioma } });
      await mutate(`/geracoes/${nova.id}`, nova, { revalidate: false });
      setUltima(nova.id);
      tocar(faixaDaFala(nova));
      mutate(RECENTES);
    } catch (erro) {
      setProblema(mensagem(erro));
    } finally {
      setEnviando(false);
    }
  }

  function inserirPausa() {
    const area = campo.current;
    if (!area) return;
    const aqui = area.selectionEnd;
    const espaco = aqui && !/\s$/.test(texto.slice(0, aqui)) ? " " : "";
    const pausa = `${espaco}[pausa 1s] `;
    setTexto(texto.slice(0, aqui) + pausa + texto.slice(aqui).trimStart());
    requestAnimationFrame(() => {
      area.focus();
      area.setSelectionRange(aqui + pausa.length, aqui + pausa.length);
    });
  }

  async function abrirArquivo(arquivo?: File) {
    if (!arquivo) return;
    const conteudo = await lerTexto(arquivo);
    setTexto(conteudo.slice(0, MAXIMO_DE_LETRAS));
    setProblema(conteudo.length > MAXIMO_DE_LETRAS ? "O arquivo é grande demais para uma fala só, e o final ficou de fora. Para textos longos, use o Estúdio." : "");
  }

  return (
    <div style={corDaVoz(achar(voz).assinatura)}>
      <h1 className="sr-only">Texto para fala</h1>
      <div className="grid gap-6 lg:grid-cols-[1fr_20rem]">
        <section aria-label="Texto" className="flex min-h-[26rem] flex-col rounded-2xl border border-linha bg-painel focus-within:border-(--voz) lg:min-h-[calc(100dvh-24rem)]">
          <textarea
            ref={campo}
            value={texto}
            onChange={(e) => setTexto(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) gerar();
            }}
            maxLength={MAXIMO_DE_LETRAS}
            aria-label="Texto para a voz falar"
            placeholder="Escreva ou cole aqui o que a voz vai falar"
            className="w-full flex-1 resize-none rounded-2xl bg-transparent p-5 text-xl leading-relaxed outline-none placeholder:text-suave max-lg:max-h-[60dvh] max-lg:field-sizing-content md:p-7"
          />
          {!texto && (
            <div className="flex flex-wrap gap-2 px-5 pb-4 md:px-7">
              {Object.entries(EXEMPLOS).map(([nome, exemplo]) => (
                <Botao key={nome} onClick={() => setTexto(exemplo)}>
                  {nome}
                </Botao>
              ))}
            </div>
          )}
          <footer className="flex flex-wrap items-center gap-2 border-t border-linha p-3 md:px-4">
            <Botao estilo="leve" onClick={inserirPausa} title="Silêncio de 1 segundo. Troque o número para mudar o tempo.">
              <Timer /> Pausa
            </Botao>
            <label className="inline-flex h-10 items-center gap-2 rounded-lg px-4 text-sm font-medium hover:bg-campo has-focus-visible:outline-2 has-focus-visible:outline-(--voz)">
              <FileUp className="size-4" /> Abrir .txt
              <input
                type="file"
                accept=".txt,.md,text/plain"
                className="sr-only"
                onChange={(e) => {
                  abrirArquivo(e.target.files?.[0]);
                  e.target.value = "";
                }}
              />
            </label>
            <p className="ml-auto text-sm text-suave">
              {texto ? `${numero(texto.length)} letras, perto de ${relogio(duracaoProvavel(texto.length, ritmo))}` : ""}
            </p>
            <Botao estilo="voz" onClick={gerar} disabled={gerando || !texto.trim()} title="Ctrl + Enter" className="h-11 px-5 text-base">
              {gerando && <LoaderCircle className="animate-spin" />}
              {gerando ? "Gerando" : "Gerar fala"}
            </Botao>
          </footer>
        </section>

        <section aria-label="Ajustes" className="space-y-6">
          <div>
            <h2 className="mb-2 text-sm font-medium">Voz</h2>
            <EscolherVoz valor={voz} aoMudar={setVoz} />
          </div>
          <Deslizante
            rotulo="Velocidade"
            mostrar={`${ritmo.toLocaleString("pt-BR", { minimumFractionDigits: 2 })}x`}
            valor={ritmo}
            minimo={0.5}
            maximo={2}
            passo={0.05}
            aoMudar={(v) => setVelocidade(String(v))}
          />
          <label className="block">
            <span className="mb-1.5 block text-sm font-medium">Idioma do texto</span>
            <EscolherIdioma valor={idioma} aoMudar={setIdioma} />
          </label>
          <Problema>{problema || (fala?.estado === "erro" ? fala.erro : "")}</Problema>
        </section>
      </div>
      <Recentes />
    </div>
  );
}

const RECENTES = "/geracoes?limite=5";

function Recentes() {
  const { data, mutate } = useSWR<Fala[]>(RECENTES, (c: string) => pedir<Fala[]>(c), {
    refreshInterval: (d) => (d?.some((f) => f.estado === "gerando") ? 700 : 0),
  });
  if (!data?.length) return null;
  return (
    <section className="mt-10">
      <div className="mb-2 flex items-center justify-between">
        <h2 className="text-lg font-semibold">Últimas falas</h2>
        <Link href="/historico" className="text-sm text-suave underline-offset-4 hover:text-tinta hover:underline">
          Ver todas
        </Link>
      </div>
      <ul className="divide-y divide-linha border-y border-linha">
        {data.map((fala) => (
          <ItemDeFala key={fala.id} fala={fala} aoApagar={() => mutate()} />
        ))}
      </ul>
    </section>
  );
}
