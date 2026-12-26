import type { NextRequest } from "next/server";

const MOTOR = `http://127.0.0.1:${process.env.SUPER_VOZ_PORTA ?? 8880}`;
const VAO = ["content-type", "range", "origin", "accept"];
const VOLTAM = ["content-type", "content-length", "content-range", "accept-ranges", "content-disposition", "etag", "last-modified", "cache-control"];

/** Repassa tudo ao motor, que só atende este computador. */
async function repassar(pedido: NextRequest, { params }: RouteContext<"/api/[...caminho]">) {
  // Sem isto, um site malicioso que apontasse o próprio domínio para 127.0.0.1 leria seus dados.
  const casa = pedido.headers.get("host")?.replace(/:\d+$/, "");
  if (casa !== "localhost" && casa !== "127.0.0.1") {
    return Response.json({ detail: "A Super Voz só atende este computador." }, { status: 403 });
  }
  const { caminho } = await params;
  const destino = `${MOTOR}/${caminho.map(encodeURIComponent).join("/")}${pedido.nextUrl.search}`;
  const cabecalhos = new Headers();
  for (const nome of VAO) {
    const valor = pedido.headers.get(nome);
    if (valor) cabecalhos.set(nome, valor);
  }
  try {
    const resposta = await fetch(destino, {
      method: pedido.method,
      headers: cabecalhos,
      body: pedido.body,
      signal: pedido.signal,
      cache: "no-store",
      ...(pedido.body && { duplex: "half" }),
    });
    const devolvidos = new Headers();
    for (const nome of VOLTAM) {
      const valor = resposta.headers.get(nome);
      if (valor) devolvidos.set(nome, valor);
    }
    return new Response(resposta.body, { status: resposta.status, headers: devolvidos });
  } catch (erro) {
    if (pedido.signal.aborted) return new Response(null, { status: 499 });
    console.error(`O motor de voz não respondeu: ${erro instanceof Error ? erro.message : erro}`);
    return Response.json({ detail: "O motor de voz está desligado. Rode ./iniciar.sh na pasta do projeto." }, { status: 503 });
  }
}

export { repassar as GET, repassar as POST, repassar as PUT, repassar as DELETE };
