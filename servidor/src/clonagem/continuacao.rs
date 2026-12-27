//! Prepara a gravação para o VoxCPM2 continuar: fala limpa, transcrita e
//! comprimida pelo codificador do modelo.
use super::*;
use replica::voxcpm::{CANAIS, Identidade};
use transcricao::Pedaco;

const HZ: usize = 16_000;
/// Quanto mais fala, mais parecida a voz; acima disso, o modelo se perde.
const MAXIMO: f64 = 30.;
/// Amostras de cada bloco do modelo: 160 ms.
const PASSO: usize = 2560;

/// Onde encerrar uma gravação longa: no último fim de frase que couber ou,
/// sem nenhum, na maior pausa entre palavras. Devolve quantos pedaços ficam.
fn encerrar(pedacos: &[Pedaco]) -> usize {
    let cabe = pedacos.iter().take_while(|p| p.inicio < MAXIMO).count();
    let cabe = cabe.max(1);
    if cabe >= pedacos.len() {
        return pedacos.len();
    }
    (1..=cabe)
        .filter(|&i| pedacos[i].texto.starts_with(' ') && pedacos[i].inicio > MAXIMO / 3.)
        .map(|i| {
            let (antes, depois) = (&pedacos[i - 1], &pedacos[i]);
            if antes.texto.ends_with(['.', '!', '?']) {
                (true, depois.inicio, i)
            } else {
                (false, depois.inicio - antes.inicio, i)
            }
        })
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map_or(cabe, |c| c.2)
}

pub(super) fn criar(som: &[f64], dir: &Path) -> Result<Identidade> {
    // Um pouco além do limite, para achar o fim da frase.
    let som = &som[..som.len().min((MAXIMO as usize + 6) * TAXA)];
    // O transcritor ouve o som original: a limpeza apaga consoantes fracas. Sem
    // um segundo de silêncio nas pontas, ele às vezes passa do português ao inglês.
    let silencio = vec![0.; HZ];
    let ouvido = entrada::reamostrar(som, TAXA, HZ);
    let mut pedacos = transcricao::transcrever(&[&silencio[..], &ouvido, &silencio].concat(), dir)?;
    for p in &mut pedacos {
        p.inicio = (p.inicio - 1.).max(0.);
    }
    let ficam = encerrar(&pedacos);
    let mut fim = som.len();
    if let Some(proximo) = pedacos.get(ficam) {
        // Corta no ponto mais baixo entre as duas palavras.
        const QUADRO: usize = TAXA / 100;
        let em = |p: &Pedaco| (p.inicio * TAXA as f64) as usize;
        let inicio = em(&pedacos[ficam - 1]);
        let volumes = volumes::<QUADRO>(&som[inicio..em(proximo)]);
        let menor = (0..volumes.len())
            .min_by(|a, b| volumes[*a].total_cmp(&volumes[*b]))
            .unwrap_or(0);
        fim = inicio + menor * QUADRO;
    }
    let texto: String = pedacos[..ficam].iter().map(|p| &p.texto[..]).collect();
    let texto = texto::espacos(&texto);
    if !texto.chars().any(char::is_alphanumeric) {
        return Err(recusar(
            "Não entendi o que foi dito nessa gravação. Fale mais perto do microfone, sem música nem outras vozes.",
        ));
    }
    let (limpo, original) = limpeza::preparar(&som[..fim], dir)?;
    let alvo = timbre::alvo(som);
    let forca = timbre::forca(original);
    let fala = entrada::reamostrar(&limpo, limpeza::TAXA_LIMPA, HZ);
    // A folga no início completa o primeiro bloco; o fim emenda na fala nova.
    let folga = fala.len().next_multiple_of(PASSO) - fala.len();
    let mut entrada = vec![0f32; folga];
    entrada.extend(fala.iter().map(|x| *x as f32));
    let mut rede = motor::sessao(&dir.join("vae_encoder.onnx"), false)?;
    let saida = rede.run(ort::inputs![
        "wav" => Tensor::from_array(([1, 1, entrada.len()], entrada))?
    ])?;
    let (_, som) = saida[0].try_extract_tensor::<f32>()?;
    ensure!(som.iter().all(|x| x.is_finite()), "Referência inesperada");
    Ok(Identidade {
        som: replica::voxcpm::transpor(som, som.len() / CANAIS),
        texto,
        alvo,
        forca,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn encerra_no_fim_de_uma_frase() {
        let fala = |partes: &[(&str, f64)]| -> Vec<_> {
            let pedacos = partes.iter().map(|(texto, inicio)| Pedaco {
                texto: (*texto).into(),
                inicio: *inicio,
            });
            pedacos.collect()
        };
        let curta = fala(&[(" Oi", 0.), (".", 0.4), (" Tudo", 1.)]);
        assert_eq!(encerrar(&curta), 3);
        let frases = [
            (" Um", 0.),
            (".", 12.),
            (" Do", 13.),
            ("is", 14.),
            (".", 20.),
        ];
        let resto = [(" Três", 21.), (" e", 28.), (" meio", 35.)];
        assert_eq!(encerrar(&fala(&[&frases[..], &resto].concat())), 5);
        let sem_ponto = [
            (" Um", 0.),
            (" dois", 11.),
            (" três", 19.),
            (" quatro", 31.),
        ];
        assert_eq!(encerrar(&fala(&sem_ponto)), 3);
    }
}
