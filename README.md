# Super Voz

Texto para fala, clonagem e mistura de vozes no seu computador, no estilo da ElevenLabs. A voz é a
[Kokoro](https://huggingface.co/hexgrad/Kokoro-82M) 1.0. Nenhum texto, áudio ou voz sai daqui.

## Usar

```bash
./iniciar.sh        # liga o motor e o site; Ctrl+C desliga os dois
```

Abra http://localhost:3000. Na primeira vez ele baixa os modelos (cerca de 350 MB), se o Super Fone ainda não
tiver baixado. Precisa de Node 22, pnpm, uv e Python 3.12. Sem placa NVIDIA funciona, porém mais devagar.

| Página | O que faz |
|---|---|
| Texto para fala | Gera a fala e já toca enquanto cria. Aceita `[pausa 1s]` no meio do texto. Baixa em MP3 ou WAV. |
| Estúdio | Textos longos em blocos, cada um com sua voz. No fim, exporta tudo num arquivo só. |
| Vozes | As 54 vozes da Kokoro e as que você criar, com amostra. |
| Clonar voz | Cria uma voz a partir de 5 a 30 segundos de áudio. A cópia é parcial: lembra a pessoa, não fica idêntica. |
| Misturar vozes | Junta de duas a quatro vozes numa nova. |
| Histórico | Tudo o que você gerou, com busca. |
| API | O mesmo formato da OpenAI, em `http://localhost:3000/api/v1`. |

As vozes criadas ficam em `~/.local/share/super-fone/vozes/kokoro`, a mesma pasta do Super Fone: o que você cria
num aparece no outro. Falas, histórico e projetos ficam em `~/.local/share/super-voz`.

## Como é feito

- `app/`, `components/`, `lib/`: o site, em Next.js. `app/api/[...caminho]` repassa os pedidos ao motor.
- `motor/`: a API em Python (FastAPI) que roda a Kokoro, guarda o histórico (SQLite) e cria as vozes.

O site e o motor só atendem este computador e recusam pedidos vindos de outros sites. Não há contas nem senha: não
coloque na internet do jeito que está.

| Variável | Padrão | Para quê |
|---|---|---|
| `PORT` | 3000 | porta do site |
| `SUPER_VOZ_PORTA` | 8880 | porta do motor |
| `SUPER_VOZ_DADOS`, `SUPER_VOZ_VOZES`, `SUPER_VOZ_MODELOS` | pastas acima e `~/.cache/super-fone` | onde guardar cada coisa |

## Mexer no código

```bash
./iniciar.sh dev                      # recarrega o site sozinho
pnpm lint
cd motor && uv run pytest             # não precisa da placa nem dos seus dados
```

## Licenças

Kokoro e inno-kokoro: Apache 2.0. O codificador de voz do inno-kokoro: CC BY-SA 3.0. Clone só a sua voz ou a de quem
autorizou.
