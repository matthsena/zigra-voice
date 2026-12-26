//! Mínimos quadrados com pesos não negativos (Lawson e Hanson, 1974).
//! São poucas colunas: refazer a decomposição a cada passo é simples e barato.

fn escalar(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn subtrair(a: &mut [f64], b: &[f64], k: f64) {
    for (x, y) in a.iter_mut().zip(b) {
        *x -= k * y;
    }
}

/// Mínimos quadrados sem restrição nas colunas escolhidas, por QR.
fn resolver(colunas: &[Vec<f64>], escolhidas: &[usize], b: &[f64]) -> Vec<f64> {
    let n = escolhidas.len();
    let mut q: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut r = vec![vec![0.; n]; n];
    let mut resto = b.to_vec();
    let mut x = vec![0.; n];
    for (j, &c) in escolhidas.iter().enumerate() {
        let mut v = colunas[c].clone();
        for (i, base) in q.iter().enumerate() {
            r[i][j] = escalar(base, &v);
            subtrair(&mut v, base, r[i][j]);
        }
        r[j][j] = escalar(&v, &v).sqrt().max(f64::MIN_POSITIVE);
        for a in &mut v {
            *a /= r[j][j];
        }
        x[j] = escalar(&v, &resto);
        subtrair(&mut resto, &v, x[j]);
        q.push(v);
    }
    for i in (0..n).rev() {
        let soma: f64 = (i + 1..n).map(|j| r[i][j] * x[j]).sum();
        x[i] = (x[i] - soma) / r[i][i];
    }
    x
}

/// Pesos `x >= 0` que minimizam `|A x - b|`, com A dada por colunas.
pub(super) fn nao_negativos(colunas: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    const TOLERANCIA: f64 = 1e-10;
    let mut x = vec![0.; colunas.len()];
    let mut ativas: Vec<usize> = vec![];
    for _ in 0..3 * colunas.len() {
        let mut residuo = b.to_vec();
        for &j in &ativas {
            subtrair(&mut residuo, &colunas[j], x[j]);
        }
        // Entra a coluna que mais reduz o erro.
        let Some((nova, _)) = (0..colunas.len())
            .filter(|j| !ativas.contains(j))
            .map(|j| (j, escalar(&colunas[j], &residuo)))
            .filter(|(_, ganho)| *ganho > TOLERANCIA)
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            break;
        };
        ativas.push(nova);
        loop {
            let z = resolver(colunas, &ativas, b);
            // Anda até o primeiro peso zerar e o retira do conjunto.
            let passo = ativas
                .iter()
                .zip(&z)
                .filter(|(_, z)| **z <= 0.)
                .map(|(&j, z)| x[j] / (x[j] - z).max(f64::MIN_POSITIVE))
                .fold(1., f64::min);
            let livre = z.iter().all(|z| *z > 0.);
            for (&j, z) in ativas.iter().zip(&z) {
                x[j] += passo * (z - x[j]);
            }
            if livre {
                break;
            }
            ativas.retain(|&j| {
                let fica = x[j] > 1e-14;
                if !fica {
                    x[j] = 0.;
                }
                fica
            });
        }
    }
    x
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn solucao_otima() {
        // Uma sequência determinística cobre sistemas com e sem solução exata.
        let mut semente = 7u64;
        let mut acaso = || {
            semente = semente
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (semente >> 33) as f64 / (1u64 << 30) as f64 - 1.
        };
        for caso in 0..200 {
            let (n, m) = (3 + caso % 12, 4 + caso % 9);
            let colunas: Vec<Vec<f64>> =
                (0..n).map(|_| (0..m).map(|_| acaso()).collect()).collect();
            let b: Vec<f64> = (0..m).map(|_| acaso()).collect();
            let x = nao_negativos(&colunas, &b);
            let mut residuo = b.clone();
            for (c, p) in colunas.iter().zip(&x) {
                subtrair(&mut residuo, c, *p);
            }
            // Condições de Karush-Kuhn-Tucker.
            for (c, p) in colunas.iter().zip(&x) {
                let g = escalar(c, &residuo);
                assert!(*p >= 0. && g < 1e-8, "caso {caso}: {p} {g}");
                assert!(*p == 0. || g.abs() < 1e-8, "caso {caso}: {p} {g}");
            }
        }
    }
}
