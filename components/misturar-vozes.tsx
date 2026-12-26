"use client";

import { ChevronDown, Dices, Plus, X } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { escreverMistura, mensagem, misturarAssinaturas, pedir, useVozes, type Voz } from "@/lib/api";
import { descricao } from "@/lib/formato";
import { guardar } from "@/lib/guardado";
import { Botao, BotaoIcone } from "./botoes";
import { Deslizante, estiloDeCampo, Problema, Titulo } from "./campos";
import { JanelaDeVozes } from "./escolher-voz";
import { corDaVoz, Selo } from "./selo";
import { BotaoTocar, faixaDaAmostra } from "./tocador";

type Ingrediente = { chave: number; voz: string; peso: number };

const MAXIMO = 4;

export function MisturarVozes() {
  const { vozes, achar, atualizar } = useVozes();
  const [ingredientes, setIngredientes] = useState<Ingrediente[]>([
    { chave: 1, voz: "pf_dora", peso: 50 },
    { chave: 2, voz: "af_heart", peso: 50 },
  ]);
  const [trocando, setTrocando] = useState<number | "nova" | null>(null);
  const [nome, setNome] = useState("");
  const [problema, setProblema] = useState("");
  const [salvando, setSalvando] = useState(false);
  const rota = useRouter();

  const total = ingredientes.reduce((soma, i) => soma + i.peso, 0);
  const partes = ingredientes.filter((i) => i.peso > 0).map((i) => ({ voz: i.voz, peso: i.peso / total }));
  const mistura = escreverMistura(partes);
  const assinatura = misturarAssinaturas(ingredientes.map((i) => ({ peso: i.peso, assinatura: achar(i.voz).assinatura })));

  const mudar = (chave: number, novo: Partial<Ingrediente>) => setIngredientes((lista) => lista.map((i) => (i.chave === chave ? { ...i, ...novo } : i)));

  function sortear() {
    // As notas mais baixas quase sempre estragam a mistura.
    const boas = vozes.filter((v) => !v.id.includes("+") && !/^[DF]/.test(v.nota ?? ""));
    if (boas.length < 2) return;
    const sorteadas = new Set<Voz>();
    const quantas = Math.random() < 0.6 ? 2 : 3;
    while (sorteadas.size < Math.min(quantas, boas.length)) sorteadas.add(boas[Math.floor(Math.random() * boas.length)]);
    setIngredientes([...sorteadas].map((v, i) => ({ chave: Date.now() + i, voz: v.id, peso: 20 + Math.round(Math.random() * 16) * 5 })));
  }

  async function salvar() {
    setSalvando(true);
    setProblema("");
    try {
      const voz = await pedir<Voz>("/vozes/misturar", { corpo: { nome, partes } });
      guardar("voz", voz.id);
      await atualizar();
      setNome("");
      rota.push("/");
    } catch (erro) {
      setProblema(mensagem(erro));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <div style={corDaVoz(assinatura)}>
      <Titulo ajuda="Junte de duas a quatro vozes e escolha quanto entra de cada uma. O resultado é uma voz nova, que fala tão rápido quanto as outras.">Misturar vozes</Titulo>
      <div className="grid gap-8 lg:grid-cols-[1fr_22rem]">
        <section aria-label="Vozes da mistura">
          <ul className="space-y-3">
            {ingredientes.map((i) => {
              const voz = achar(i.voz);
              return (
                <li key={i.chave} style={corDaVoz(voz.assinatura)} className="rounded-2xl border border-linha bg-painel p-4">
                  <div className="flex items-center gap-2">
                    <button type="button" onClick={() => setTrocando(i.chave)} className="flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left hover:text-(--voz)">
                      <Selo assinatura={voz.assinatura} className="size-12" />
                      <span className="min-w-0">
                        <span className="flex items-center gap-1 font-medium">
                          <span className="truncate">{voz.nome}</span>
                          <ChevronDown className="size-4 shrink-0" aria-label="Trocar" />
                        </span>
                        <span className="block truncate text-sm text-suave">{descricao(voz)}</span>
                      </span>
                    </button>
                    <BotaoTocar faixa={faixaDaAmostra(voz)} rotulo={`só ${voz.nome}`} className="size-9" />
                    <BotaoIcone rotulo={`Tirar ${voz.nome}`} disabled={ingredientes.length <= 2} onClick={() => setIngredientes((l) => l.filter((x) => x.chave !== i.chave))}>
                      <X />
                    </BotaoIcone>
                  </div>
                  <div className="mt-3">
                    <Deslizante
                      rotulo={`Quanto de ${voz.nome}`}
                      mostrar={`${Math.round((i.peso / (total || 1)) * 100)}%`}
                      valor={i.peso}
                      minimo={5}
                      maximo={100}
                      passo={5}
                      aoMudar={(peso) => mudar(i.chave, { peso })}
                    />
                  </div>
                </li>
              );
            })}
          </ul>
          <div className="mt-3 flex flex-wrap gap-2">
            <Botao onClick={() => setTrocando("nova")} disabled={ingredientes.length >= MAXIMO}>
              <Plus /> Adicionar voz
            </Botao>
            <Botao estilo="leve" onClick={sortear}>
              <Dices /> Sortear
            </Botao>
          </div>
        </section>

        <section aria-label="Resultado" className="flex flex-col items-center gap-5 self-start rounded-2xl border border-linha bg-painel p-6 lg:sticky lg:top-8">
          <Selo assinatura={assinatura} className="size-52" />
          <div className="flex items-center gap-3">
            <BotaoTocar faixa={{ ...faixaDaAmostra(achar(mistura)), titulo: "Teste da mistura" }} rotulo="a mistura" className="size-12" />
            <span className="font-medium">Ouvir a mistura</span>
          </div>
          <form
            className="w-full space-y-3"
            onSubmit={(e) => {
              e.preventDefault();
              salvar();
            }}
          >
            <label className="block">
              <span className="mb-1.5 block text-sm font-medium">Nome da voz nova</span>
              <input value={nome} onChange={(e) => setNome(e.target.value)} maxLength={40} className={estiloDeCampo} />
            </label>
            <Problema>{problema}</Problema>
            <Botao type="submit" estilo="voz" disabled={!nome.trim() || salvando} className="w-full">
              Salvar e usar
            </Botao>
          </form>
        </section>
      </div>
      {trocando !== null && (
        <JanelaDeVozes
          soSimples
          atual={ingredientes.find((i) => i.chave === trocando)?.voz ?? ""}
          aoFechar={() => setTrocando(null)}
          aoEscolher={(voz) => (trocando === "nova" ? setIngredientes((l) => [...l, { chave: Date.now(), voz, peso: 50 }]) : mudar(trocando, { voz }))}
        />
      )}
    </div>
  );
}
