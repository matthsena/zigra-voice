"use client";

import { Check, Copy } from "lucide-react";
import { useState, useSyncExternalStore } from "react";
import { useVozes, VOZ_PADRAO } from "@/lib/api";
import { useGuardado } from "@/lib/guardado";
import { Titulo } from "./campos";
import { EscolherVoz } from "./escolher-voz";

const EXEMPLOS = {
  Python: (base: string, voz: string) => `from openai import OpenAI

cliente = OpenAI(base_url="${base}", api_key="local")

with cliente.audio.speech.with_streaming_response.create(
    model="kokoro",
    voice="${voz}",
    input="Olá! Esta fala foi feita no meu computador.",
) as resposta:
    resposta.stream_to_file("fala.mp3")`,
  JavaScript: (base: string, voz: string) => `import { writeFile } from "node:fs/promises";
import OpenAI from "openai";

const cliente = new OpenAI({ baseURL: "${base}", apiKey: "local" });

const resposta = await cliente.audio.speech.create({
  model: "kokoro",
  voice: "${voz}",
  input: "Olá! Esta fala foi feita no meu computador.",
});
await writeFile("fala.mp3", Buffer.from(await resposta.arrayBuffer()));`,
  cURL: (base: string, voz: string) => `curl ${base}/audio/speech \\
  -H "Content-Type: application/json" \\
  -d '{"model": "kokoro", "voice": "${voz}", "input": "Olá! Esta fala foi feita no meu computador."}' \\
  -o fala.mp3`,
};

const CAMPOS = [
  ["input", "O texto, com até 50.000 letras. Aceita [pausa 1s] no meio."],
  ["voice", "O código de uma voz, ou uma mistura, como pf_dora*0.7 + af_heart*0.3."],
  ["response_format", "mp3 (padrão), wav ou pcm (16 bits, 24 kHz, mono)."],
  ["speed", "De 0.5 a 2. O padrão é 1."],
  ["language", "Idioma do texto: pt-br (padrão), en-us, en-gb, es, fr-fr, it ou hi."],
];

const semAssinatura = () => () => {};

export function ApiLocal() {
  const origem = useSyncExternalStore(semAssinatura, () => window.location.origin, () => "http://localhost:3000");
  const [linguagem, setLinguagem] = useState<keyof typeof EXEMPLOS>("Python");
  const [vozAtual] = useGuardado("voz", VOZ_PADRAO);
  const [escolhida, setEscolhida] = useState<string | null>(null);
  const { achar } = useVozes();
  const voz = escolhida ?? vozAtual;
  const base = `${origem}/api/v1`;
  const codigo = EXEMPLOS[linguagem](base, voz);

  return (
    <div className="max-w-3xl">
      <Titulo ajuda="Use as vozes nos seus programas. O formato é o mesmo da OpenAI: num programa que já usa a API deles, basta trocar o endereço e a voz.">API</Titulo>
      <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-[8rem_1fr] sm:items-center">
        <dt className="text-sm font-medium">Endereço</dt>
        <dd>
          <Copiavel texto={base} />
        </dd>
        <dt className="text-sm font-medium">Chave</dt>
        <dd className="text-suave">Não precisa. A API só atende programas deste computador.</dd>
        <dt className="text-sm font-medium">Voz do exemplo</dt>
        <dd className="space-y-2">
          <EscolherVoz valor={voz} aoMudar={setEscolhida} />
        </dd>
        <dt className="text-sm font-medium">Código da voz</dt>
        <dd>
          <Copiavel texto={achar(voz).id} />
        </dd>
      </dl>

      <section className="mt-8 overflow-hidden rounded-2xl border border-linha bg-painel">
        <div className="flex items-center justify-between border-b border-linha p-2">
          <div role="group" aria-label="Linguagem do exemplo" className="flex gap-1">
            {(Object.keys(EXEMPLOS) as (keyof typeof EXEMPLOS)[]).map((nome) => (
              <button
                key={nome}
                type="button"
                aria-pressed={nome === linguagem}
                onClick={() => setLinguagem(nome)}
                className="h-9 rounded-lg px-3 text-sm text-suave hover:text-tinta aria-pressed:bg-campo aria-pressed:font-medium aria-pressed:text-tinta"
              >
                {nome}
              </button>
            ))}
          </div>
          <Copiar texto={codigo} />
        </div>
        <pre className="overflow-x-auto p-5 font-mono text-sm leading-relaxed">
          <code>{codigo}</code>
        </pre>
      </section>

      <section className="mt-8">
        <h2 className="mb-2 text-lg font-semibold">Campos</h2>
        <dl className="divide-y divide-linha border-y border-linha">
          {CAMPOS.map(([nome, texto]) => (
            <div key={nome} className="grid gap-1 py-3 sm:grid-cols-[11rem_1fr]">
              <dt className="font-mono text-sm">{nome}</dt>
              <dd className="text-suave">{texto}</dd>
            </div>
          ))}
        </dl>
        <p className="mt-4 text-suave">
          A lista de vozes fica em <span className="font-mono text-sm text-tinta">/audio/voices</span>. As falas feitas pela API não entram no histórico.
        </p>
      </section>
    </div>
  );
}

function Copiavel({ texto }: { texto: string }) {
  return (
    <span className="inline-flex max-w-full items-center gap-1 rounded-lg border border-linha bg-painel pl-3">
      <code className="truncate font-mono text-sm">{texto}</code>
      <Copiar texto={texto} />
    </span>
  );
}

function Copiar({ texto }: { texto: string }) {
  const [copiado, setCopiado] = useState(false);
  return (
    <button
      type="button"
      aria-label={copiado ? "Copiado" : "Copiar"}
      title={copiado ? "Copiado" : "Copiar"}
      onClick={async () => {
        await navigator.clipboard.writeText(texto);
        setCopiado(true);
        setTimeout(() => setCopiado(false), 1500);
      }}
      className="grid size-9 shrink-0 place-items-center rounded-lg text-suave hover:text-tinta"
    >
      {copiado ? <Check className="size-4" /> : <Copy className="size-4" />}
    </button>
  );
}
