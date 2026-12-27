# Zigra Voice

Estúdio de voz local com [Kokoro 1.0](https://huggingface.co/hexgrad/Kokoro-82M) e clonagem de voz com o [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2). Sem uma placa NVIDIA de 6 GB ou mais, a clonagem usa o [Chatterbox Multilingual em português do Brasil](https://huggingface.co/ResembleAI/Chatterbox-Multilingual-pt-br). Escreva um texto, ouça a narração durante a geração e baixe o áudio em MP3 ou WAV. Textos, gravações e vozes são processados neste computador.

## Iniciar

Em Linux x86-64, instale o Rust com o [rustup](https://rustup.rs) e um compilador C/C++ (`build-essential` em Debian/Ubuntu). Depois, na pasta do projeto:

```bash
cargo run --release
```

Abra [localhost:3000](http://localhost:3000) em um navegador com WebAssembly. Para desligar, pressione **Ctrl+C** no terminal onde iniciou o servidor.

O Cargo compila o site e o servidor em um único executável. Na primeira execução, o programa baixa o que faltar e confere cada arquivo por SHA-256: os modelos (cerca de 260 MB), o ONNX Runtime e o eSpeak NG. Com uma placa NVIDIA, baixa também o ONNX Runtime para CUDA 12 e as bibliotecas da NVIDIA, se o sistema não tiver todas, cerca de 3,3 GB em disco. Para dispensar a placa e esse download, use `ZIGRA_DISPOSITIVO=cpu cargo run --release`. Os modelos existentes do Super Fone são reaproveitados.

O modelo das vozes clonadas é maior e é baixado em segundo plano, com o progresso na página **Clonar voz**. O resto do programa funciona durante o download, que continua de onde parou se for interrompido. O servidor escolhe o modelo pela placa de vídeo:

| Modelo | Quando | Download | Resultado |
| --- | --- | --- | --- |
| VoxCPM2 | Placa NVIDIA com 6 GB ou mais; ocupa cerca de 4 GB dela | 2,9 GB | Mais parecido com a gravação |
| Chatterbox | Nas outras máquinas | 3,3 GB | Menos parecido, mas roda no processador |

Depois de baixar o Chatterbox, o servidor converte os pesos oficiais e apaga o que não usa mais: ficam 2,5 GB em disco. A conversão precisa de mais 1,5 GB livres por alguns instantes. Se você já usava o Chatterbox e passou para o VoxCPM2, pode apagar a pasta `~/.cache/super-fone/chatterbox-pt-br`.

Para usar o programa sem a pasta do projeto, rode `cargo install --path servidor` e depois `zigra-voice`.

## Produzir uma narração

- **Texto para fala:** digite ou importe `.txt` ou `.md` com até 50.000 caracteres. Use `[pausa 1s]` ou `[pausa 0,5s]` para inserir silêncio. **Ctrl+Enter** gera a fala. O botão ao lado de “Gerando” cancela o trabalho.
- **Estúdio:** importe até um milhão de caracteres. Escolha a voz inicial e ajuste voz, velocidade e ordem de cada bloco. As edições são salvas automaticamente; **Ctrl+S** salva na hora. Se outra aba modificar o projeto, escolha qual versão manter. A exportação inclui 0,6 s de silêncio entre blocos.
- **Biblioteca:** ouça as 54 vozes da Kokoro, a mistura padrão Dora + Heart e suas vozes personalizadas. O idioma selecionado controla a leitura; a voz influencia o sotaque.
- **Misturar vozes:** combine duas a quatro vozes, ajuste os pesos e teste a mistura antes de salvar.
- **Clonar voz:** grave ou envie de 10 a 30 segundos de fala (o mínimo são 5), com até 60 MB, em WAV, MP3, M4A (AAC-LC ou ALAC), WebM, Ogg (Opus ou Vorbis), FLAC ou AIFF. Em português, a voz clonada reproduz o timbre, o tom e o ritmo da gravação. Com o VoxCPM2, ela também fala os demais idiomas disponíveis com a própria voz clonada. Misturas, e outros idiomas em máquinas com Chatterbox, usam uma aproximação feita pelo inno-kokoro. Use apenas sua voz ou uma voz que você tenha autorização para clonar.
  - A qualidade depende da gravação. Fale perto do microfone, em um lugar silencioso, sem música, com o tom que você quer ouvir depois. O servidor reduz o ruído e encurta as pausas, mas parte do timbre se perde nesse processo; para compensar, o envelope espectral da fala gerada é equilibrado com o da gravação original. O VoxCPM2 aproveita até 30 segundos: quanto mais fala, mais parecida a voz. Ele também precisa do texto dito na gravação, que o servidor transcreve sozinho.
  - Vozes clonadas em versões anteriores são atualizadas no primeiro uso, a partir da gravação guardada.
- **Histórico:** pesquise pelo texto ou pelo nome da voz. Clique na forma de onda para ouvir a partir daquele ponto. O menu da fala permite copiar, reutilizar, baixar e excluir.

## API local

Em [API local](http://localhost:3000/api-local), selecione uma voz e copie um exemplo para cURL, Python ou JavaScript. A rota de síntese aceita o formato da API de fala da OpenAI:

```bash
curl -f http://localhost:3000/api/v1/audio/speech \
  -H 'Content-Type: application/json' \
  -d '{"model":"kokoro","input":"Olá, mundo!","voice":"pf_dora","language":"pt-br","speed":1,"response_format":"wav"}' \
  -o fala.wav
```

`voice` aceita um identificador ou uma combinação como `pf_dora*0.7 + af_heart*0.3`. A velocidade vai de `0.5` a `2`. Os idiomas são `pt-br`, `en-us`, `en-gb`, `es`, `fr-fr`, `it` e `hi`.

| Rota | Uso |
| --- | --- |
| `POST /api/v1/audio/speech` | Síntese avulsa, sem entrada no histórico. MP3 (padrão), WAV ou PCM mono, 16 bits little-endian, 24 kHz. |
| `GET /api/v1/audio/voices`, `GET /api/v1/models` | Identificadores das vozes e dos modelos. |
| `GET /api/saude` | Modelo em uso, estado de carregamento, uso de GPU, erros do motor e download do modelo de clonagem. |
| `/api/geracoes` | Criação e consulta de falas persistidas. `/{id}/ao-vivo` transmite MP3; `/{id}/audio` entrega o arquivo. |
| `/api/projetos` | Projetos, blocos e versões. `/{id}/gerar` sintetiza os blocos pendentes e `/{id}/audio` exporta o conjunto. |
| `/api/vozes` | Catálogo, amostras, misturas, clonagem e remoção de vozes personalizadas. |

O servidor escuta em `127.0.0.1` e verifica o endereço e a origem das requisições. Programas locais podem usar a API sem autenticação. Evite expor a porta em rede ou por túnel.

## Configuração e dados

As pastas do Super Voz e as chaves `super-voz:*` no armazenamento do navegador foram mantidas para preservar o histórico, os projetos e as preferências. Abra o mesmo endereço e porta de antes para recuperar o rascunho salvo pelo navegador.

| Variável | Padrão | Uso |
| --- | --- | --- |
| `PORT` | `3000` | Porta única para o site e a API. |
| `SUPER_VOZ_DADOS` | `~/.local/share/super-voz` | Banco SQLite `super-voz.db`, falas e amostras. |
| `SUPER_VOZ_VOZES` | `~/.local/share/super-fone/vozes/kokoro` | Matrizes e identidades de voz, receitas de mistura e gravações de referência. |
| `SUPER_VOZ_MODELOS` | `~/.cache/super-fone` | Arquivos da Kokoro, do inno-kokoro e do modelo das vozes clonadas. |
| `ZIGRA_DISPOSITIVO` | automático | Use `cpu` para desativar a aceleração CUDA da síntese. |
| `ZIGRA_CLONAGEM` | automático | Use `VoxCPM2` ou `Chatterbox` para escolher o modelo das vozes clonadas. |
| `ZIGRA_LIBS` | `~/.cache/zigra-voice` | ONNX Runtime, eSpeak NG e bibliotecas CUDA. |
| `ORT_DYLIB_PATH` | automático | Usa outro ONNX Runtime 1.32, já instalado. |
| `ZIGRA_OCIOSO` | `180` | Segundos sem uso antes de liberar o modelo. O servidor verifica a cada 10 s. |

Para fazer um backup, feche o servidor e copie as pastas de dados e vozes. A pasta de vozes é compartilhada com o Super Fone: excluir uma voz remove também a receita ou a gravação original nessa pasta. As falas já geradas ficam no histórico.

## Arquitetura e memória

- `web/`: interface em Rust compilada para WebAssembly. `web-sys` interage com o DOM, áudio e microfone. `wasm-bindgen` gera a ponte JavaScript carregada por `web/static/inicio.js`.
- `servidor/build.rs`: compila o site e embute no executável as páginas, a fonte, os ícones e a identidade visual da Zigra.
- `servidor/src/`: servidor Rust com Axum, SQLite, filas separadas para editor e Estúdio, inferência por ONNX Runtime e codificação MP3. O streaming usa buffers limitados. A exportação lê cada bloco em sequência.
- `servidor/src/instalar.rs`: baixa os modelos e as bibliotecas nativas e informa onde elas estão aos processos de síntese e clonagem.
- `servidor/src/texto/`: divide o texto em trechos, escreve números e abreviações por extenso e obtém os fonemas pela biblioteca eSpeak NG.
- `servidor/src/clonagem/`: lê a gravação e cria a voz. Limpa o som; para o VoxCPM2, transcreve e comprime a fala e mede o perfil de timbre da gravação original; para o Chatterbox, extrai a identidade de quem fala; para a Kokoro, mede timbre, tom e ritmo e monta a matriz com o inno-kokoro.
- `servidor/src/replica/`: fala com as vozes clonadas. `voxcpm/` continua a gravação com o texto novo e equilibra o envelope espectral com o perfil guardado; `chatterbox/` encaixa os pesos oficiais nos grafos ONNX e gera os símbolos de fala.

O servidor e a interface são escritos em Rust. ONNX Runtime, eSpeak NG, CUDA e o codificador MP3 LAME são bibliotecas nativas em C e C++, carregadas pelo servidor.

A primeira fala carrega a Kokoro em um processo separado do mesmo executável. Em máquinas NVIDIA compatíveis, a síntese tenta usar CUDA; se a inicialização falhar, usa CPU. Após inatividade, o servidor encerra esse processo para liberar a memória e o contexto CUDA. O próximo pedido volta a pagar o custo de carregamento. As vozes clonadas usam um segundo processo, com as mesmas regras. Em uma RTX 3070, o VoxCPM2 abre em uns 5 segundos, gera a fala em um terço da duração dela e ocupa 1,6 GB de RAM. Só no processador, o Chatterbox demora umas 4 vezes a duração. A clonagem também usa um processo próprio, na CPU, que termina ao concluir o pedido.

## Desenvolvimento e testes

```bash
cargo run                         # compilação mais rápida, para desenvolver
cargo test --workspace            # só os testes que dispensam downloads
cargo test --workspace -- --include-ignored   # todos, com os modelos reais, na CPU (4 GB de download na primeira vez)
ZIGRA_DISPOSITIVO=cuda cargo test --workspace -- --include-ignored   # os mesmos, na placa de vídeo
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p zigra-web --target wasm32-unknown-unknown -- -D warnings
```

Após editar qualquer arquivo, inclusive CSS e HTML, rode `cargo run` novamente. Compilar não interrompe um servidor que já está no ar. Os testes de ponta a ponta (`servidor/tests/api.rs`) iniciam o servidor em uma porta livre, geram uma referência sintética para a clonagem e descartam os dados ao final. Os arquivos `.jsonl` em `servidor/src/texto/` guardam as leituras e pronúncias esperadas.

## Créditos

Identidade visual: Zigra. DM Sans: [OFL](web/static/OFL.txt). Ícones: [Lucide](web/static/LUCIDE.txt). Kokoro e inno-kokoro: Apache 2.0. Codificador de voz do inno-kokoro: CC BY-SA 3.0. O código da clonagem é uma adaptação em Rust do inno-kokoro 0.4.0 ([Apache 2.0](servidor/src/clonagem/LICENSE)). VoxCPM2, da OpenBMB: Apache 2.0, nos [grafos ONNX da Moonbox](https://huggingface.co/moonbox-dev/VoxCPM2-ONNX). Transcrição da gravação: [Parakeet TDT 0.6b v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), da NVIDIA, CC BY 4.0, convertido e quantizado pelo [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0). Chatterbox, da Resemble AI: MIT. Grafos ONNX do Chatterbox: [onnx-community](https://huggingface.co/onnx-community/chatterbox-multilingual-ONNX) e [Masterx](https://huggingface.co/Masterx/chatterbox-multilingual-v3-ONNX). O áudio gerado aqui não recebe a marca d’água Perth do Chatterbox original. Redução de ruído DPDFNet, da CEVA: Apache 2.0. eSpeak NG: GPL 3.0. ONNX Runtime: MIT. Symphonia: MPL 2.0.
