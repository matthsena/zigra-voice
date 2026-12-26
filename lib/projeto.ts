import { useCallback, useEffect, useRef, useState } from "react";
import { mensagem, pedir, Recusado, type Fala, type Projeto } from "./api";

type Conteudo = Pick<Projeto, "titulo" | "idioma" | "blocos">;
type Audios = { mudado: number; geracoes: Record<string, string | null>; falas: Record<string, Fala> };
type Gerados = Audios & { problema: string };

/** O que vai para o motor. O áudio de cada bloco fica de fora, porque quem cuida dele é o próprio motor. */
const escrever = ({ titulo, idioma, blocos }: Conteudo) =>
  JSON.stringify({ titulo, idioma, blocos: blocos.map(({ id, texto, voz, velocidade }) => ({ id, texto, voz, velocidade })) });

/** Ao fechar a aba, o navegador só termina de enviar o que tem menos de 64 KB. */
const cabeNaDespedida = (corpo: string) => new Blob([corpo]).size < 60_000;

/**
 * Um projeto aberto, que se salva sozinho.
 *
 * O salvamento não mora num efeito: o Next esconde a página de onde se saiu, sem desmontar, e escondida
 * ela não roda efeitos, mas ainda recebe os áudios que pediu.
 */
export function useProjeto(inicial: Projeto) {
  const { id } = inicial;
  const [conteudo, setConteudo] = useState<Conteudo>(inicial);
  const [falas, setFalas] = useState(inicial.falas);
  const [salvo, setSalvo] = useState<"sim" | "não" | "falhou" | "conflito">("sim");
  const [naoSalvou, setNaoSalvou] = useState("");
  const [doInicio] = useState(() => escrever(inicial));
  const atual = useRef(conteudo);
  const noMotor = useRef(doInicio);
  const versao = useRef<number | undefined>(inicial.mudado); // muda a cada salvamento, desta aba ou de outra
  const espera = useRef<number | undefined>(undefined);
  const enviando = useRef(false);
  const falhou = useRef(false);
  const fila = useRef<Promise<unknown>>(Promise.resolve());

  /** Um pedido por vez: dois ao mesmo tempo poderiam chegar trocados, e o mais velho venceria. */
  const naVez = useCallback(<T>(fazer: () => Promise<T>): Promise<T> => {
    const vez = fila.current.then(async () => {
      enviando.current = true;
      try {
        return await fazer();
      } finally {
        enviando.current = false;
      }
    });
    fila.current = vez.catch(() => {});
    return vez;
  }, []);

  const receber = useCallback((novos: Audios) => {
    versao.current = novos.mudado;
    atual.current = { ...atual.current, blocos: atual.current.blocos.map((b) => (b.id in novos.geracoes ? { ...b, geracao: novos.geracoes[b.id] } : b)) };
    setConteudo(atual.current);
    setFalas((atuais) => ({ ...atuais, ...novos.falas }));
  }, []);

  const salvar = useCallback(
    () =>
      naVez(async function tentar(): Promise<boolean> {
        clearTimeout(espera.current);
        espera.current = undefined;
        const corpo = escrever(atual.current);
        try {
          if (corpo !== noMotor.current) {
            const resposta = await pedir<{ mudado: number } | Audios>(`/projetos/${id}`, { metodo: "PUT", corpo: { ...JSON.parse(corpo), mudado: versao.current } });
            versao.current = resposta.mudado;
            noMotor.current = corpo;
            if ("geracoes" in resposta) receber(resposta);
          }
          falhou.current = false;
          setNaoSalvou("");
          if (!espera.current) setSalvo("sim"); // com a espera marcada, algo mudou enquanto salvava
          return true;
        } catch (erro) {
          falhou.current = true;
          const codigo = erro instanceof Recusado ? erro.codigo : 503;
          setSalvo(codigo === 409 ? "conflito" : "falhou");
          setNaoSalvou(mensagem(erro));
          // Motor desligado: tenta até voltar. Se foi recusa, insistir não muda nada.
          if (codigo >= 500) espera.current ??= window.setTimeout(() => naVez(tentar), 3_000);
          return false;
        }
      }),
    [id, naVez, receber],
  );

  const mudar = useCallback(
    (novo: Partial<Conteudo> | ((projeto: Conteudo) => Partial<Conteudo>)) => {
      atual.current = { ...atual.current, ...(typeof novo === "function" ? novo(atual.current) : novo) };
      setConteudo(atual.current);
      setSalvo("não");
      // A espera não recomeça a cada tecla: quem escreve sem parar também é salvo.
      espera.current ??= window.setTimeout(salvar, 800);
    },
    [salvar],
  );

  const manterEsta = useCallback(() => {
    versao.current = undefined;
    noMotor.current = ""; // mesmo sem nada por salvar, esta versão vai por cima
    salvar();
  }, [salvar]);

  /** Pede ao motor o áudio dos blocos que faltam, ou só dos escolhidos. */
  const gerar = useCallback(
    async (blocos?: string[]): Promise<Gerados | null> => {
      if (!(await salvar())) return null; // o aviso de que não salvou já está na tela
      return naVez(async () => {
        try {
          const feito = await pedir<Gerados>(`/projetos/${id}/gerar`, { corpo: { blocos: blocos ?? null, mudado: versao.current } });
          receber(feito);
          return feito;
        } catch (erro) {
          if (!(erro instanceof Recusado && erro.codigo === 409)) throw erro;
          setSalvo("conflito");
          setNaoSalvou(mensagem(erro));
          return null;
        }
      });
    },
    [id, naVez, receber, salvar],
  );

  useEffect(() => {
    const falta = () => {
      const corpo = escrever(atual.current);
      return corpo === noMotor.current ? null : corpo;
    };
    const antesDeFechar = (e: BeforeUnloadEvent) => {
      const corpo = falta();
      if (!corpo || (cabeNaDespedida(corpo) && !falhou.current)) return;
      e.preventDefault(); // o navegador pergunta se quer sair, e enquanto isso o envio termina
      salvar();
    };
    const aoFechar = async () => {
      const corpo = falta();
      if (!corpo) return;
      // Não dá para esperar a vez. Se há outro envio no caminho, a versão conhecida já não vale.
      const mudado = enviando.current ? undefined : versao.current;
      const resposta = await pedir<{ mudado: number }>(`/projetos/${id}`, { metodo: "PUT", corpo: { ...JSON.parse(corpo), mudado }, manter: cabeNaDespedida(corpo) }).catch(() => null);
      if (!resposta) return;
      versao.current = resposta.mudado; // a página pode voltar pelo botão de voltar do navegador
      noMotor.current = corpo;
    };
    window.addEventListener("beforeunload", antesDeFechar);
    window.addEventListener("pagehide", aoFechar);
    return () => {
      window.removeEventListener("beforeunload", antesDeFechar);
      window.removeEventListener("pagehide", aoFechar);
      if (espera.current) salvar();
    };
  }, [id, salvar]);

  return { ...conteudo, falas, setFalas, mudar, salvo, naoSalvou, manterEsta, gerar };
}
