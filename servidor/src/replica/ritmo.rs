//! Muda a velocidade da fala sem mudar o tom, por sobreposição de trechos
//! parecidos (WSOLA).
use std::f32::consts::PI;

const JANELA: usize = 960;
const PASSO: usize = JANELA / 2;
const BUSCA: usize = 240;

pub fn ajustar(som: Vec<f32>, ritmo: f32) -> Vec<f32> {
    if (ritmo - 1.).abs() < 0.01 || som.len() < 2 * JANELA {
        return som;
    }
    let janela: Vec<_> = (0..JANELA)
        .map(|i| 0.5 - 0.5 * (2. * PI * i as f32 / JANELA as f32).cos())
        .collect();
    let mut saida = vec![0.; (som.len() as f32 / ritmo) as usize + 2 * JANELA];
    let mut anterior = 0;
    let mut fim = 0;
    for k in 0.. {
        let centro = (k as f32 * PASSO as f32 * ritmo) as usize;
        if centro + JANELA > som.len() || anterior + PASSO + JANELA > som.len() {
            break;
        }
        // O trecho que melhor continua o anterior, perto da posição ideal.
        let continuacao = &som[anterior + PASSO..][..PASSO];
        let inicio = if k == 0 {
            0
        } else {
            let faixa = centro.saturating_sub(BUSCA)..=(centro + BUSCA).min(som.len() - JANELA);
            let nota = |i: usize| {
                let (mut produto, mut energia) = (0f32, 1e-6f32);
                for (a, b) in som[i..][..PASSO].iter().zip(continuacao) {
                    produto += a * b;
                    energia += a * a;
                }
                produto / energia.sqrt()
            };
            faixa
                .map(|i| (nota(i), i))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(centro, |x| x.1)
        };
        let destino = k * PASSO;
        for (i, peso) in janela.iter().enumerate() {
            saida[destino + i] += som[inicio + i] * peso;
        }
        anterior = inicio;
        fim = destino + JANELA;
    }
    saida.truncate(fim);
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn muda_a_duracao_e_mantem_o_tom() {
        let som: Vec<_> = (0..48_000)
            .map(|i| (2. * PI * 200. * i as f32 / 24_000.).sin())
            .collect();
        for ritmo in [0.5, 0.8, 1.5, 2.] {
            let v = ajustar(som.clone(), ritmo);
            let esperado = som.len() as f32 / ritmo;
            assert!(
                (v.len() as f32 - esperado).abs() < 0.04 * esperado,
                "{ritmo}: {}",
                v.len()
            );
            // 200 ciclos por segundo cruzam o zero 400 vezes.
            let meio = &v[JANELA..v.len() - JANELA];
            let cruzes = meio.windows(2).filter(|p| p[0] < 0. && p[1] >= 0.).count();
            let hz = cruzes as f32 * 24_000. / meio.len() as f32;
            assert!((hz - 200.).abs() < 4., "{ritmo}: {hz} Hz");
        }
        assert_eq!(ajustar(som.clone(), 1.).len(), som.len());
    }
}
