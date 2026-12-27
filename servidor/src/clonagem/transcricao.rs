//! Transcreve a gravação com o Parakeet TDT 0.6b v3 da NVIDIA (CC-BY-4.0).
//! Adaptação em Rust da entrada e da busca do sherpa-onnx (Apache-2.0, ver LICENSE).
use super::*;

const FAIXAS: usize = 128;
/// Segundos de cada quadro do codificador.
const QUADRO: f64 = 0.08;

/// Um pedaço de palavra e o instante, em segundos, em que ele começa.
pub(super) struct Pedaco {
    pub texto: String,
    pub inicio: f64,
}

/// Espectro mel a cada 10 ms, uma faixa após a outra, com média 0 e desvio 1.
fn espectro(som: &[f64]) -> Vec<f32> {
    // Quadros centrados, com as bordas espelhadas.
    let inicio = som[..120].iter().rev();
    let som: Vec<_> = inicio
        .chain(som)
        .chain(som.iter().rev().take(200))
        .copied()
        .collect();
    // Teto de 7600 Hz e janela Povey, como no sherpa-onnx.
    let filtros = espectro::slaney(FAIXAS, 512, 7600.);
    let janela: Vec<_> = hann(400, 399).iter().map(|x| x.powf(0.85)).collect();
    let fft = fourier(512)[0].clone();
    let mut buf = vec![Complex::default(); 512];
    let mut faixas = vec![vec![]; FAIXAS];
    for quadro in som.windows(400).step_by(160) {
        buf.fill(Complex::default());
        for (i, x) in quadro.iter().enumerate() {
            buf[i] = Complex::from((x - 0.97 * quadro[i.saturating_sub(1)]) * janela[i]);
        }
        fft.process(&mut buf);
        for (faixa, filtro) in faixas.iter_mut().zip(&filtros) {
            let energia: f64 = filtro.iter().map(|&(k, p)| buf[k].norm_sqr() * p).sum();
            faixa.push((energia + f64::from(f32::EPSILON) / 2.).ln());
        }
    }
    let normais = faixas.iter().flat_map(|faixa| {
        let [media, desvio] = estatisticas(faixa, false);
        faixa
            .iter()
            .map(move |x| ((x - media) / (desvio + 1e-5)) as f32)
    });
    normais.collect()
}

/// Busca gulosa: cada pedaço encontrado e o seu quadro. `notas` recebe o quadro e
/// o pedaço que acabou de sair, e avalia os pedaços, com o vazio por último, e
/// quantos quadros avançar.
fn decodificar(
    quadros: usize,
    vazio: usize,
    mut notas: impl FnMut(usize, Option<usize>) -> Result<Vec<f32>>,
) -> Result<Vec<(usize, usize)>> {
    let mut saida = vec![];
    let mut novo = Some(vazio);
    let (mut quadro, mut seguidos) = (0, 0);
    while quadro < quadros {
        let notas = notas(quadro, novo)?;
        let (pedacos, avancos) = notas.split_at(vazio + 1);
        let mut avanco = argmax(avancos);
        novo = Some(argmax(pedacos)).filter(|p| *p != vazio);
        if let Some(pedaco) = novo {
            saida.push((pedaco, quadro));
            seguidos += 1;
        }
        // Sem este limite, a busca poderia nunca sair do quadro.
        if avanco == 0 && (novo.is_none() || seguidos == 5) {
            avanco = 1;
        }
        if avanco > 0 {
            seguidos = 0;
        }
        quadro += avanco;
    }
    Ok(saida)
}

/// Transcreve a fala, em 16 kHz.
pub(super) fn transcrever(som: &[f64], dir: &Path) -> Result<Vec<Pedaco>> {
    if som.len() < 400 {
        return Ok(vec![]);
    }
    let abrir = |nome: &str| motor::sessao(&dir.join(format!("{nome}.int8.onnx")), false);
    let mel = espectro(som);
    let n = mel.len() / FAIXAS;
    let mut codificador = abrir("encoder")?;
    let (largura, total, quadros, fala) = {
        let saida = codificador.run(ort::inputs![
            Tensor::from_array(([1, FAIXAS, n], mel))?,
            Tensor::from_array(([1], vec![n as i64]))?
        ])?;
        let (forma, fala) = saida[0].try_extract_tensor::<f32>()?;
        let quadros = saida[1].try_extract_tensor::<i64>()?.1[0];
        (
            forma[1] as usize,
            forma[2] as usize,
            quadros as usize,
            fala.to_vec(),
        )
    };
    drop(codificador);

    let texto = fs::read_to_string(dir.join("tokens.txt"))?;
    let vocabulario: Vec<_> = texto
        .lines()
        .filter_map(|l| Some(l.rsplit_once(' ')?.0))
        .collect();
    let (mut previsor, mut juncao) = (abrir("decoder")?, abrir("joiner")?);
    let zeros = || Tensor::from_array(([2, 1, 640], vec![0f32; 2 * 640])).map(|t| t.into_dyn());
    // A última saída do previsor e os dois estados dele.
    let mut memoria = [zeros()?, zeros()?, zeros()?];
    let pedacos = decodificar(quadros, vocabulario.len() - 1, |quadro, novo| {
        if let Some(pedaco) = novo {
            let mut saida = previsor.run(ort::inputs![
                Tensor::from_array(([1, 1], vec![pedaco as i32]))?,
                Tensor::from_array(([1], vec![1i32]))?,
                &memoria[1],
                &memoria[2]
            ])?;
            for (m, nome) in memoria.iter_mut().zip(["outputs", "states", "162"]) {
                *m = saida.remove(nome).context("Estado ausente")?;
            }
        }
        let coluna: Vec<_> = fala.iter().skip(quadro).step_by(total).copied().collect();
        let saida = juncao.run(ort::inputs![
            Tensor::from_array(([1, largura, 1], coluna))?,
            &memoria[0]
        ])?;
        Ok(saida[0].try_extract_tensor::<f32>()?.1.to_vec())
    })?;
    Ok(pedacos
        .into_iter()
        .map(|(pedaco, quadro)| Pedaco {
            texto: vocabulario[pedaco].replace('▁', " "),
            inicio: quadro as f64 * QUADRO,
        })
        .collect())
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn busca_avanca_e_repete() {
        // Pedaço 2 é o vazio. Cada passo: quadro esperado, pedaço que entrou, resposta.
        let passos = [
            (0, Some(2), (0, 0)),
            (0, Some(0), (1, 2)),
            (2, Some(1), (2, 0)),
            (3, None, (1, 0)),
            (3, Some(1), (1, 0)),
            (3, Some(1), (1, 0)),
            (3, Some(1), (1, 0)),
            (3, Some(1), (1, 0)),
            (4, Some(1), (2, 4)),
        ];
        let mut passos = passos.into_iter();
        let pedacos = decodificar(8, 2, |quadro, novo| {
            let (q, n, (pedaco, avanco)) = passos.next().unwrap();
            assert_eq!((quadro, novo), (q, n));
            let mut notas = vec![0.; 3 + 5];
            notas[pedaco] = 1.;
            notas[3 + avanco] = 1.;
            Ok(notas)
        });
        assert!(passos.next().is_none());
        let esperado = [(0, 0), (1, 0), (1, 3), (1, 3), (1, 3), (1, 3), (1, 3)];
        assert_eq!(pedacos.unwrap(), esperado);
    }
}
