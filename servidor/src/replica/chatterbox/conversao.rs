//! Encaixa os pesos oficiais em português do Brasil nos grafos ONNX públicos.
//! Um grafo só guarda o nome e a posição de cada peso; os valores ficam ao lado.
use super::*;
use half::f16;
use std::{f64::consts::PI, os::unix::fs::FileExt};

/// Baixados e descartados depois da conversão.
pub const ORIGINAL: &str = "t3_pt_br.safetensors";
/// Gravado por último: indica que a conversão terminou.
pub const TABELAS: &str = "tabelas.safetensors";
pub const CODIFICADOR: &str = "codificador.onnx";
pub const LINGUAGEM_GPU: &str = "language_model_fp16.onnx";
pub const LINGUAGEM_CPU: &str = "language_model_q4.onnx";

#[derive(Deserialize)]
struct Posicao {
    shape: Vec<usize>,
    dtype: String,
    data_offsets: [u64; 2],
}
/// Um safetensors grande demais para caber inteiro na memória.
struct Pesos {
    arquivo: fs::File,
    inicio: u64,
    indice: HashMap<String, Value>,
}
impl Pesos {
    fn abrir(caminho: &Path) -> Result<Self> {
        let arquivo = fs::File::open(caminho)?;
        let mut n = [0; 8];
        arquivo.read_exact_at(&mut n, 0)?;
        let n = u64::from_le_bytes(n);
        ensure!(n < 1 << 24, "Cabeçalho inesperado");
        let mut cabecalho = vec![0; n as usize];
        arquivo.read_exact_at(&mut cabecalho, 8)?;
        Ok(Self {
            arquivo,
            inicio: 8 + n,
            indice: serde_json::from_slice(&cabecalho)?,
        })
    }
    fn ler(&self, nome: &str) -> Result<(Vec<f32>, Vec<usize>)> {
        let p = self
            .indice
            .get(nome)
            .with_context(|| format!("Falta o peso {nome}"))?;
        let p = Posicao::deserialize(p)?;
        ensure!(p.dtype == "F32", "Formato inesperado em {nome}");
        let [a, b] = p.data_offsets;
        let mut bytes = vec![0; (b - a) as usize];
        self.arquivo.read_exact_at(&mut bytes, self.inicio + a)?;
        Ok((vozes::decimais(&bytes), p.shape))
    }
}

/// Campos de tamanho variável de uma mensagem Protocol Buffers.
fn campos(mut b: &[u8]) -> Result<Vec<(u64, &[u8])>> {
    fn varint(b: &mut &[u8]) -> Result<u64> {
        let mut v = 0;
        for i in 0..10 {
            let (&x, resto) = b.split_first().context("ONNX truncado")?;
            *b = resto;
            v |= u64::from(x & 127) << (7 * i);
            if x < 128 {
                return Ok(v);
            }
        }
        anyhow::bail!("ONNX inválido")
    }
    let mut saida = vec![];
    while !b.is_empty() {
        let chave = varint(&mut b)?;
        let n = match chave & 7 {
            0 => {
                varint(&mut b)?;
                continue;
            }
            1 => 8,
            2 => varint(&mut b)? as usize,
            5 => 4,
            _ => anyhow::bail!("ONNX inválido"),
        };
        let (valor, resto) = b.split_at_checked(n).context("ONNX truncado")?;
        b = resto;
        if chave & 7 == 2 {
            saida.push((chave >> 3, valor));
        }
    }
    Ok(saida)
}
struct Externo {
    nome: String,
    posicao: u64,
    tamanho: usize,
}
/// Pesos que o grafo espera no arquivo de dados.
fn externos(onnx: &[u8]) -> Result<Vec<Externo>> {
    const GRAFO: u64 = 7;
    const PESO: u64 = 5;
    const NOME: u64 = 8;
    const EXTERNO: u64 = 13;
    let mut saida = vec![];
    for (_, grafo) in campos(onnx)?.into_iter().filter(|c| c.0 == GRAFO) {
        for (_, peso) in campos(grafo)?.into_iter().filter(|c| c.0 == PESO) {
            let mut e = Externo {
                nome: String::new(),
                posicao: 0,
                tamanho: 0,
            };
            for (campo, v) in campos(peso)? {
                if campo == NOME {
                    e.nome = String::from_utf8(v.to_vec())?;
                } else if campo == EXTERNO {
                    let par = campos(v)?;
                    if let [(1, chave), (2, valor)] = par[..] {
                        let valor = || Ok::<_, anyhow::Error>(std::str::from_utf8(valor)?.parse()?);
                        match chave {
                            b"offset" => e.posicao = valor()?,
                            b"length" => e.tamanho = valor()? as usize,
                            _ => (),
                        }
                    }
                }
            }
            if e.tamanho > 0 {
                saida.push(e);
            }
        }
    }
    Ok(saida)
}

/// Codificação de posição rotativa com a escala do Llama 3.
fn rotacao(cosseno: bool) -> Vec<f32> {
    let passos: Vec<_> = (0..32)
        .map(|i| {
            let f = 500_000f64.powf(-f64::from(i) / 32.);
            let voltas = 8192. * f / (2. * PI);
            let mistura = ((voltas - 1.) / 3.).clamp(0., 1.);
            f * (mistura + (1. - mistura) / 8.)
        })
        .collect();
    (0..131_072)
        .flat_map(|t| {
            passos.iter().map(move |f| {
                let x = f64::from(t) * f;
                (if cosseno { x.cos() } else { x.sin() }) as f32
            })
        })
        .collect()
}

/// Matriz (saídas × entradas) ou vetor com o nome usado pelo grafo.
fn peso(pesos: &Pesos, nome: &str) -> Result<(Vec<f32>, usize)> {
    let ler = |n: &str| pesos.ler(n).map(|(v, forma)| (v, forma[forma.len() - 1]));
    if nome.ends_with("_cache") {
        return Ok((rotacao(nome.starts_with("cos")), 32));
    }
    if nome.starts_with("lm_head") {
        return ler("speech_head.weight");
    }
    if nome.contains("final_norm") {
        return ler("tfmr.norm.weight");
    }
    let nome = nome
        .strip_prefix("model.")
        .with_context(|| format!("Peso desconhecido: {nome}"))?;
    let base = format!("tfmr.{}", nome.replace(".attn.", ".self_attn."));
    if let Some((camada, _)) = base.split_once("qkv_proj") {
        let mut tudo = vec![];
        for parte in ["q", "k", "v"] {
            tudo.extend(ler(&format!("{camada}{parte}_proj.weight"))?.0);
        }
        return Ok((tudo, LARGURA));
    }
    let raiz = base
        .split_once(".MatMul")
        .map_or(&*base, |(r, _)| r)
        .trim_end_matches(".weight");
    ler(&format!("{raiz}.weight"))
}

/// Quatro bits por peso, com uma escala a cada 32, no formato de MatMulNBits.
fn quatro_bits(v: &[f32]) -> (Vec<u8>, Vec<f32>) {
    let mut bytes = Vec::with_capacity(v.len() / 2);
    let mut escalas = Vec::with_capacity(v.len() / 32);
    for bloco in v.as_chunks::<32>().0 {
        let maior = bloco
            .iter()
            .fold(0f32, |a, x| if x.abs() > a.abs() { *x } else { a });
        let escala = maior / -8.;
        let nivel = |x: f32| {
            let q = if escala == 0. { 0. } else { x / escala };
            (q.round_ties_even() + 8.).clamp(0., 15.) as u8
        };
        bytes.extend(
            bloco
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| nivel(*a) | (nivel(*b) << 4)),
        );
        escalas.push(escala);
    }
    (bytes, escalas)
}
fn em_f16(v: impl Iterator<Item = f32>) -> Vec<u8> {
    v.flat_map(|x| f16::from_f32(x).to_le_bytes()).collect()
}
fn em_f32(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Grava o arquivo de dados de um dos grafos do modelo de linguagem.
fn linguagem(dir: &Path, grafo: &str, pesos: &Pesos) -> Result<()> {
    let lista = externos(&fs::read(dir.join(grafo))?)?;
    ensure!(!lista.is_empty(), "Grafo sem pesos externos");
    let meia_precisao = grafo == LINGUAGEM_GPU;
    let saida = fs::File::create(dir.join(format!("{grafo}_data")))?;
    let mut escalas = (String::new(), vec![]);
    for e in lista {
        let bytes = if let Some(base) = e.nome.strip_suffix("_scales") {
            ensure!(escalas.0 == base, "Ordem inesperada em {}", e.nome);
            em_f32(&escalas.1)
        } else {
            let (v, colunas) = peso(pesos, &e.nome)?;
            if let Some(base) = e.nome.strip_suffix("_Q4") {
                let (bytes, novas) = quatro_bits(&v);
                escalas = (base.into(), novas);
                bytes
            } else if !meia_precisao {
                em_f32(&v)
            } else if e.nome.contains("MatMul") {
                // O grafo de 16 bits guarda as matrizes transpostas.
                em_f16((0..colunas).flat_map(|c| v.iter().skip(c).step_by(colunas).copied()))
            } else {
                em_f16(v.into_iter())
            }
        };
        ensure!(bytes.len() == e.tamanho, "Tamanho inesperado em {}", e.nome);
        saida.write_all_at(&bytes, e.posicao)?;
    }
    Ok(saida.sync_all()?)
}

/// O grafo público corta a referência em 6 segundos; o modelo aceita 10.
fn codificador(dir: &Path) -> Result<()> {
    let mut onnx = fs::read(dir.join("speech_encoder.onnx"))?;
    let [antes, depois] = [6, 10].map(|s: i64| (s * audio::TAXA as i64).to_le_bytes());
    let achados: Vec<_> = (0..onnx.len() - 8)
        .filter(|&i| onnx[i..i + 8] == antes)
        .collect();
    let [i] = achados[..] else {
        anyhow::bail!("Grafo do codificador inesperado");
    };
    onnx[i..i + 8].copy_from_slice(&depois);
    Ok(fs::write(dir.join(CODIFICADOR), onnx)?)
}

pub fn converter(dir: &Path) -> Result<()> {
    let pesos = Pesos::abrir(&dir.join(ORIGINAL))?;
    codificador(dir)?;
    linguagem(dir, LINGUAGEM_GPU, &pesos)?;
    linguagem(dir, LINGUAGEM_CPU, &pesos)?;
    let mut tabelas = vec![];
    let mut nomes: Vec<_> = pesos
        .indice
        .keys()
        .filter(|n| n.starts_with("cond_enc.") || (n.contains("_emb.") && !n.starts_with("tfmr")))
        .collect();
    nomes.sort();
    for nome in nomes {
        let (v, forma) = pesos.ler(nome)?;
        tabelas.push((nome, forma, em_f16(v.into_iter())));
    }
    let visao = tabelas
        .iter()
        .map(|(nome, forma, bytes)| Ok((nome, TensorView::new(Dtype::F16, forma.clone(), bytes)?)))
        .collect::<Result<Vec<_>>>()?;
    let parcial = dir.join(format!("{TABELAS}.parcial"));
    safetensors::serialize_to_file(visao, None, &parcial)?;
    fs::rename(parcial, dir.join(TABELAS))?;
    Ok(fs::remove_file(dir.join(ORIGINAL))?)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quantizacao_em_quatro_bits() {
        let v: Vec<_> = (0..64).map(|i| (i as f32 - 40.) / 40.).collect();
        let (bytes, escalas) = quatro_bits(&v);
        assert_eq!((bytes.len(), escalas.len()), (32, 2));
        for (i, x) in v.iter().enumerate() {
            let q = (bytes[i / 2] >> (4 * (i % 2))) & 15;
            let volta = (f32::from(q) - 8.) * escalas[i / 32];
            assert!(
                (volta - x).abs() <= escalas[i / 32].abs(),
                "{i}: {volta} {x}"
            );
        }
        assert_eq!(quatro_bits(&[0.; 32]), (vec![0x88; 16], vec![-0.]));
    }

    #[test]
    fn pesos_externos_do_grafo() {
        fn campo(n: u8, v: &[u8]) -> Vec<u8> {
            [&[n << 3 | 2, v.len() as u8], v].concat()
        }
        let par = |k: &[u8], v: &[u8]| campo(13, &[campo(1, k), campo(2, v)].concat());
        let peso = [
            vec![8, 4],
            campo(8, b"lm_head"),
            par(b"location", b"x"),
            par(b"offset", b"300"),
            par(b"length", b"16"),
        ];
        let onnx = campo(7, &campo(5, &peso.concat()));
        let lista = externos(&onnx).unwrap();
        assert_eq!(lista.len(), 1);
        assert_eq!(
            (&*lista[0].nome, lista[0].posicao, lista[0].tamanho),
            ("lm_head", 300, 16)
        );
        assert!(externos(&onnx[..onnx.len() - 1]).is_err());
    }
}
