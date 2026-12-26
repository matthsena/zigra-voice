import { useEffect } from "react";
import useSWR from "swr";

export type Parte = { voz: string; peso: number };

export type Voz = {
  id: string;
  nome: string;
  tipo: "pronta" | "clonada" | "mistura";
  origem: string | null;
  genero: "feminina" | "masculina" | null;
  nota: string | null;
  partes: Parte[] | null;
  tem_gravacao: boolean;
  /** Quando foi criada, em segundos; 0 nas prontas. Muda se a voz for refeita com o mesmo nome. */
  criada: number;
  assinatura: number[];
};

export type Fala = {
  id: string;
  texto: string;
  voz: string;
  voz_nome: string;
  idioma: string;
  velocidade: number;
  estado: "gerando" | "pronta" | "erro";
  erro: string;
  duracao: number;
  demora: number;
  picos: number[];
  criada: number;
};

export type Bloco = { id: string; texto: string; voz: string; velocidade: number; geracao: string | null };

export type Projeto = {
  id: string;
  titulo: string;
  idioma: string;
  mudado: number;
  blocos: Bloco[];
  falas: Record<string, Fala>;
};

export type ResumoDeProjeto = { id: string; titulo: string; mudado: number; blocos: number; vozes: string[]; duracao: number };

export const IDIOMAS: Record<string, string> = {
  "pt-br": "Português",
  "en-us": "Inglês (EUA)",
  "en-gb": "Inglês (Reino Unido)",
  es: "Espanhol",
  "fr-fr": "Francês",
  it: "Italiano",
  hi: "Hindi",
};

export const VOZ_PADRAO = "pf_dora*0.5 + af_heart*0.5";
export const MAXIMO_DE_LETRAS = 50_000;

/** O motor recusou o pedido. Sem resposta nenhuma, o erro é um `Error` comum. */
export class Recusado extends Error {
  constructor(
    motivo: string,
    readonly codigo: number,
  ) {
    super(motivo);
  }
}
export const sumiu = (erro: unknown) => erro instanceof Recusado && erro.codigo === 404;

export async function pedir<T>(caminho: string, opcoes?: { metodo?: string; corpo?: unknown; formulario?: FormData; manter?: boolean }): Promise<T> {
  const { metodo, corpo, formulario, manter } = opcoes ?? {};
  let resposta: Response;
  try {
    resposta = await fetch(`/api${caminho}`, {
      method: metodo ?? (corpo || formulario ? "POST" : "GET"),
      headers: corpo ? { "content-type": "application/json" } : undefined,
      body: formulario ?? (corpo ? JSON.stringify(corpo) : undefined),
      keepalive: manter,
    });
  } catch {
    throw new Error("O site não respondeu. Veja se o ./iniciar.sh ainda está rodando.");
  }
  if (!resposta.ok) {
    const { detail } = await resposta.json().catch(() => ({ detail: null }));
    throw new Recusado(detail ?? `Algo deu errado (código ${resposta.status}).`, resposta.status);
  }
  return resposta.status === 204 ? (undefined as T) : resposta.json();
}

export const mensagem = (erro: unknown) => (erro instanceof Error ? erro.message : String(erro));

/** Uma voz refeita com o mesmo nome ganha outro endereço; senão o navegador repetiria o som da antiga. */
type VozNoEndereco = Pick<Voz, "id" | "criada">;
export const enderecoDaAmostra = (voz: VozNoEndereco) => `/api/vozes/amostra?voz=${encodeURIComponent(voz.id)}&v=${voz.criada}`;
export const enderecoDaGravacao = (voz: VozNoEndereco) => `/api/vozes/gravacao?voz=${encodeURIComponent(voz.id)}&v=${voz.criada}`;
export const enderecoParaBaixar = (id: string, formato: "mp3" | "wav") => `/api/geracoes/${id}/audio?formato=${formato}&anexo=true`;

const buscar = <T>(caminho: string) => pedir<T>(caminho);

export function useMotor() {
  const { data, error } = useSWR<{ pronta: boolean; na_placa: boolean; erro: string }>("/saude", buscar, {
    refreshInterval: (d) => (d?.pronta ? 15_000 : 1_000),
    errorRetryInterval: 2_000,
  });
  return { ...data, desligado: Boolean(error) };
}

/**
 * Pergunta de novo a cada 2 s até o motor voltar. É um efeito, e não a insistência do SWR, porque aquela
 * se perde se a pessoa estiver em outra página na hora; o efeito recomeça quando ela volta.
 */
export function useInsistir(erro: unknown, perguntar: () => void) {
  useEffect(() => {
    if (!erro || sumiu(erro)) return;
    const espera = setTimeout(perguntar, 2_000);
    return () => clearTimeout(espera);
  }, [erro, perguntar]);
}

/** Acompanha uma fala; enquanto ela está sendo criada, pergunta várias vezes por segundo. */
export function useFala(id: string | null | undefined) {
  const { data, error, mutate } = useSWR<Fala>(id ? `/geracoes/${id}` : null, buscar, {
    refreshInterval: (f) => (f?.estado === "gerando" ? 400 : 0),
    revalidateOnFocus: false,
    shouldRetryOnError: false,
  });
  useInsistir(error, mutate);
  return sumiu(error) ? undefined : data; // apagada, ou perdida quando o motor foi religado
}

export function useVozes() {
  const { data, error, isLoading, mutate } = useSWR<Voz[]>("/vozes", buscar);
  const vozes = data ?? [];
  return { vozes, erro: error, carregando: isLoading, atualizar: mutate, achar: (id: string) => achar(vozes, id) };
}

export function lerMistura(id: string): Parte[] {
  return id.split("+").map((parte) => {
    const [voz, peso] = parte.split("*");
    return { voz: voz.trim(), peso: Number(peso ?? 1) || 0 };
  });
}

export const escreverMistura = (partes: Parte[]) => partes.map((p) => `${p.voz}*${p.peso.toFixed(3)}`).join(" + ");

/** A assinatura é linear: a da mistura é a média das partes, sem perguntar ao motor. */
export function misturarAssinaturas(partes: { assinatura: number[]; peso: number }[]): number[] {
  const total = partes.reduce((soma, p) => soma + p.peso, 0) || 1;
  return Array.from({ length: 24 }, (_, i) => partes.reduce((soma, p) => soma + (p.assinatura[i] ?? 0) * p.peso, 0) / total);
}

function achar(vozes: Voz[], id: string): Voz {
  const pronta = vozes.find((v) => v.id === id);
  if (pronta) return pronta;
  const partes = lerMistura(id);
  const achadas = partes.map((p) => ({ peso: p.peso, voz: vozes.find((v) => v.id === p.voz) }));
  return {
    id,
    nome: achadas.map((a, i) => a.voz?.nome ?? partes[i].voz).join(" + "),
    tipo: "mistura",
    origem: null,
    genero: null,
    nota: null,
    partes: partes.length > 1 ? partes : null,
    tem_gravacao: false,
    criada: Math.max(...achadas.map((a) => a.voz?.criada ?? 0)),
    assinatura: misturarAssinaturas(achadas.map((a) => ({ peso: a.peso, assinatura: a.voz?.assinatura ?? [] }))),
  };
}
