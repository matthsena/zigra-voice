import iniciar from "./pkg/zigra_web.js";

iniciar().catch((erro) => {
  console.error(erro);
  document.getElementById("app").textContent =
    "Não foi possível abrir o Zigra Voice. Atualize a página e verifique se o navegador permite WebAssembly.";
});
