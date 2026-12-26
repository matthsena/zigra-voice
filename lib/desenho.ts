/** O desenho e a cor de uma voz, tirados dos 24 números da assinatura dela. */

export function matiz(assinatura: number[]): number {
  const [x = 0, y = 0] = assinatura;
  const angulo = ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;
  // De 130 a 440 graus: pula os amarelos, que em botões viram um oliva apagado.
  return Math.round(130 + (angulo * 310) / 360) % 360;
}

/** Uma curva fechada e espelhada: cada número afasta ou aproxima a borda do centro. */
export function contorno(numeros: number[], raio: number, variacao: number): string {
  const volta = [...numeros, ...numeros.slice(1, -1).reverse()];
  const pontos = volta.map((n, i) => {
    const angulo = -Math.PI / 2 + (2 * Math.PI * i) / volta.length;
    const r = raio * (1 - variacao + variacao * Math.tanh(n / 1.1));
    return [50 + r * Math.cos(angulo), 50 + r * Math.sin(angulo)];
  });
  const ponto = (i: number) => pontos[(i + pontos.length) % pontos.length];
  const f = (n: number) => n.toFixed(2);
  const curvas = pontos.map((_, i) => {
    const [a, b, c, d] = [ponto(i - 1), ponto(i), ponto(i + 1), ponto(i + 2)];
    return `C${f(b[0] + (c[0] - a[0]) / 6)} ${f(b[1] + (c[1] - a[1]) / 6)} ${f(c[0] - (d[0] - b[0]) / 6)} ${f(c[1] - (d[1] - b[1]) / 6)} ${f(c[0])} ${f(c[1])}`;
  });
  return `M${f(pontos[0][0])} ${f(pontos[0][1])}${curvas.join("")}Z`;
}
