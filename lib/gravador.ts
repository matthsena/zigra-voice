import { useCallback, useEffect, useRef, useState } from "react";

const MAXIMO = 30; // segundos: é o que a clonagem aproveita

type Aparelho = { fluxo: MediaStream; gravador: MediaRecorder; som: AudioContext; relogio: number };

/** Grava do microfone que o navegador estiver usando, sem filtros que mudem a voz. */
export function useGravador(aoTerminar: (gravacao: File) => void) {
  const aparelho = useRef<Aparelho | null>(null);
  const [estado, setEstado] = useState<"parado" | "pedindo" | "gravando">("parado");
  const [segundos, setSegundos] = useState(0);
  const [volume, setVolume] = useState(0);
  const [microfone, setMicrofone] = useState("");
  const [problema, setProblema] = useState("");

  const soltar = useCallback(() => {
    const a = aparelho.current;
    aparelho.current = null;
    if (!a) return;
    clearInterval(a.relogio);
    a.fluxo.getTracks().forEach((t) => t.stop());
    a.som.close();
  }, []);

  const pedido = useRef(0); // só o último vale
  const desistir = useCallback(() => void pedido.current++, []);
  useEffect(() => {
    return () => {
      // Quem sai da página no meio desiste da gravação.
      desistir();
      if (aparelho.current) aparelho.current.gravador.onstop = null;
      soltar();
      setEstado("parado");
    };
  }, [desistir, soltar]);

  const parar = useCallback(() => aparelho.current?.gravador.stop(), []);

  async function gravar() {
    const este = ++pedido.current;
    setProblema("");
    setEstado("pedindo");
    try {
      const fluxo = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
      // Saiu enquanto o navegador pedia permissão: sem isto, gravaria escondido.
      if (pedido.current !== este) return fluxo.getTracks().forEach((t) => t.stop());
      const som = new AudioContext();
      const medidor = som.createAnalyser();
      medidor.fftSize = 1024;
      som.createMediaStreamSource(fluxo).connect(medidor);
      const amostras = new Float32Array(medidor.fftSize);
      const gravador = new MediaRecorder(fluxo, { audioBitsPerSecond: 192_000 });
      const partes: Blob[] = [];
      const inicio = performance.now();
      gravador.ondataavailable = (e) => partes.push(e.data);
      gravador.onstop = () => {
        soltar();
        setEstado("parado");
        const tipo = gravador.mimeType.split(";")[0];
        aoTerminar(new File(partes, `gravacao.${tipo.split("/")[1]}`, { type: tipo }));
      };
      const relogio = window.setInterval(() => {
        medidor.getFloatTimeDomainData(amostras);
        setVolume(Math.min(1, Math.max(...amostras.map(Math.abs)) * 1.6));
        const passou = (performance.now() - inicio) / 1000;
        setSegundos(passou);
        if (passou >= MAXIMO) parar();
      }, 80);
      aparelho.current = { fluxo, gravador, som, relogio };
      setMicrofone(fluxo.getAudioTracks()[0]?.label ?? "");
      setSegundos(0);
      gravador.start();
      setEstado("gravando");
    } catch (erro) {
      if (pedido.current !== este) return;
      setEstado("parado");
      const nome = erro instanceof DOMException ? erro.name : "";
      setProblema(
        nome === "NotAllowedError"
          ? "O navegador bloqueou o microfone. Libere o acesso no cadeado da barra de endereço."
          : nome === "NotFoundError"
            ? "Nenhum microfone encontrado. Você pode enviar um arquivo."
            : "Não consegui abrir o microfone. Você pode enviar um arquivo.",
      );
    }
  }

  return { estado, segundos, volume, microfone, problema, gravar, parar, maximo: MAXIMO };
}
