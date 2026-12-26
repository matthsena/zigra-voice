"use client";

import { FileAudio, LoaderCircle, Mic, Square } from "lucide-react";
import Link from "next/link";
import { useCallback, useState } from "react";
import { enderecoDaAmostra, enderecoDaGravacao, mensagem, pedir, useVozes, type Voz } from "@/lib/api";
import { relogio } from "@/lib/formato";
import { useGravador } from "@/lib/gravador";
import { guardar } from "@/lib/guardado";
import { Botao, estiloDeBotao } from "./botoes";
import { estiloDeCampo, Problema, Titulo } from "./campos";
import { corDaVoz, Selo } from "./selo";

const LEITURA =
  "Hoje cedo eu abri a janela e o cheiro de café já tinha tomado conta da rua inteira. O vizinho do lado cantava baixinho, o cachorro dele corria atrás de um passarinho, e eu fiquei ali, sem pressa nenhuma. Será que vai chover mais tarde? Acho que não! Mas, por via das dúvidas, vou levar o guarda-chuva azul.";

export function ClonarVoz() {
  const [nome, setNome] = useState("");
  const [audio, setAudio] = useState<File | null>(null);
  const [autorizado, setAutorizado] = useState(false);
  const [criando, setCriando] = useState(false);
  const [problema, setProblema] = useState("");
  const [pronta, setPronta] = useState<Voz | null>(null);
  const { vozes, atualizar } = useVozes();
  const gravador = useGravador(escolher);

  function escolher(arquivo: File) {
    setProblema("");
    setAudio(arquivo);
  }

  async function clonar() {
    if (!audio) return;
    setCriando(true);
    setProblema("");
    const formulario = new FormData();
    formulario.set("nome", nome);
    formulario.set("autorizado", String(autorizado));
    formulario.set("audio", audio);
    try {
      const voz = await pedir<Voz>("/vozes/clonar", { formulario });
      await atualizar();
      setPronta(voz);
    } catch (erro) {
      setProblema(mensagem(erro));
    } finally {
      setCriando(false);
    }
  }

  function recomecar() {
    setPronta(null);
    setAudio(null);
    setNome("");
    setAutorizado(false);
  }

  // Se ela foi apagada em outra página, volta ao formulário.
  if (pronta && vozes.some((v) => v.id === pronta.id)) return <VozPronta voz={pronta} aoRecomecar={recomecar} />;

  const gravando = gravador.estado === "gravando";
  const falta = !audio ? "Grave ou envie um áudio" : !nome.trim() ? "Dê um nome para a voz" : !autorizado ? "Confirme a autorização" : "";

  return (
    <div className="mx-auto max-w-2xl">
      <Titulo ajuda="A cópia pega parte do timbre: lembra a pessoa, mas não fica idêntica. A gravação e a voz ficam só neste computador.">Clonar voz</Titulo>
      <div className="space-y-6">
        <section aria-label="Áudio" className="rounded-2xl border border-linha bg-painel p-5">
          <p className="text-sm text-suave">Leia em voz alta, no seu tom normal, num lugar sem barulho:</p>
          <p className="mt-2 text-lg leading-relaxed">{LEITURA}</p>
          <div className="mt-5 flex flex-wrap items-center gap-3">
            {gravando ? (
              <Botao estilo="perigo" onClick={gravador.parar}>
                <Square fill="currentColor" /> Parar
              </Botao>
            ) : (
              <Botao estilo={audio ? "comum" : "principal"} onClick={gravador.gravar} disabled={gravador.estado === "pedindo"}>
                <Mic /> {audio ? "Gravar de novo" : "Gravar"}
              </Botao>
            )}
            {!gravando && (
              <label className={`${estiloDeBotao()} has-focus-visible:outline-2 has-focus-visible:outline-(--voz)`}>
                <FileAudio /> Enviar arquivo
                <input
                  type="file"
                  accept="audio/*,video/*"
                  className="sr-only"
                  onChange={(e) => {
                    const arquivo = e.target.files?.[0];
                    if (arquivo) escolher(arquivo);
                    e.target.value = "";
                  }}
                />
              </label>
            )}
            {gravando && (
              <div className="flex min-w-40 flex-1 items-center gap-3">
                <div className="h-2 flex-1 overflow-hidden rounded-full bg-campo">
                  <div className="h-full origin-left rounded-full bg-(--voz) transition-transform duration-100" style={{ transform: `scaleX(${gravador.volume})` }} />
                </div>
                <span className="text-sm text-suave tabular-nums">
                  {relogio(gravador.segundos)} de {relogio(gravador.maximo)}
                </span>
              </div>
            )}
          </div>
          {gravando && gravador.microfone && <p className="mt-2 text-sm text-suave">Gravando com {gravador.microfone}</p>}
          {audio && !gravando && (
            <div className="mt-4">
              <p className="mb-1.5 truncate text-sm text-suave">{audio.name}</p>
              <OuvirArquivo arquivo={audio} />
            </div>
          )}
          <p className="mt-4 text-sm text-suave">
            O melhor é ter de 15 a 30 segundos com uma pessoa só falando. Para gravar pelos AirPods sem entrar no modo chamada, use o botão Clonar voz do Super Fone: a voz aparece aqui também.
          </p>
        </section>
        <Problema>{gravador.problema}</Problema>
        <label className="block">
          <span className="mb-1.5 block text-sm font-medium">Nome da voz</span>
          <input value={nome} onChange={(e) => setNome(e.target.value)} maxLength={40} className={estiloDeCampo} />
        </label>
        <label className="flex items-start gap-3">
          <input type="checkbox" checked={autorizado} onChange={(e) => setAutorizado(e.target.checked)} className="mt-1 size-4 accent-(--voz)" />
          <span>Esta voz é minha, ou a pessoa me autorizou a cloná-la.</span>
        </label>
        <Problema>{problema}</Problema>
        <div className="flex flex-wrap items-center gap-3">
          <Botao estilo="voz" className="h-11 px-5 text-base" onClick={clonar} disabled={criando || gravando || Boolean(falta)}>
            {criando && <LoaderCircle className="animate-spin" />}
            {criando ? "Clonando" : "Clonar voz"}
          </Botao>
          <span className="text-sm text-suave">{gravando ? "" : falta}</span>
        </div>
      </div>
    </div>
  );
}

/** O endereço de um arquivo do computador vale só enquanto a página está na tela; ao voltar, é criado de novo. */
function OuvirArquivo({ arquivo }: { arquivo: File }) {
  const ligar = useCallback(
    (som: HTMLAudioElement) => {
      const endereco = URL.createObjectURL(arquivo);
      som.src = endereco;
      return () => {
        som.pause();
        URL.revokeObjectURL(endereco);
      };
    },
    [arquivo],
  );
  return <audio ref={ligar} controls className="w-full" />;
}

/** O Next só esconde a página de onde se saiu: sem isto, o som continuaria sem ninguém ver de onde vem. */
const calarAoSair = (som: HTMLAudioElement) => () => som.pause();

function VozPronta({ voz, aoRecomecar }: { voz: Voz; aoRecomecar: () => void }) {
  return (
    <div style={corDaVoz(voz.assinatura)} className="mx-auto max-w-2xl">
      <Titulo ajuda="Compare a gravação com a cópia. Se não gostar, tente outro áudio, mais limpo ou mais longo.">A voz {voz.nome} está pronta</Titulo>
      <div className="flex flex-col items-center gap-6 rounded-2xl border border-linha bg-painel p-6 sm:flex-row">
        <Selo assinatura={voz.assinatura} className="size-32" />
        <div className="w-full space-y-4">
          <div>
            <p className="mb-1 text-sm font-medium">Gravação original</p>
            <audio ref={calarAoSair} controls src={enderecoDaGravacao(voz)} className="w-full" />
          </div>
          <div>
            <p className="mb-1 text-sm font-medium">Voz clonada</p>
            <audio ref={calarAoSair} controls src={enderecoDaAmostra(voz)} className="w-full" />
          </div>
        </div>
      </div>
      <div className="mt-6 flex flex-wrap gap-2">
        <Link href="/" onClick={() => guardar("voz", voz.id)} className={estiloDeBotao("principal")}>
          Usar esta voz
        </Link>
        <Botao onClick={aoRecomecar}>Clonar outra</Botao>
        <Link href="/vozes" className={estiloDeBotao("leve")}>
          Ver todas as vozes
        </Link>
      </div>
    </div>
  );
}
