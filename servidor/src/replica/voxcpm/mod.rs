//! VoxCPM2, da OpenBMB (Apache-2.0), nos grafos ONNX da Moonbox. O modelo
//! continua a gravação de referência: a fala nova herda dela o timbre, o tom e
//! o ritmo. Para isso, precisa também do texto dito na gravação.
use super::*;

mod gerador;

pub use gerador::executar;

/// Números que descrevem cada quadro de som.
pub const CANAIS: usize = 64;
/// O modelo lê e escreve quatro quadros por vez: 160 ms.
pub const BLOCO: usize = 4 * CANAIS;

/// Troca linhas e colunas de uma matriz com `colunas` colunas.
pub fn transpor(m: &[f32], colunas: usize) -> Vec<f32> {
    (0..colunas)
        .flat_map(|c| m.iter().skip(c).step_by(colunas).copied())
        .collect()
}

/// A gravação de referência, já comprimida, e o que ela diz.
pub struct Identidade {
    pub som: Vec<f32>,
    pub texto: String,
}
impl Identidade {
    pub fn gravar(&self, arquivo: &Path) -> Result<()> {
        let tabelas = [
            ("som", Dtype::F32, CANAIS, em_bytes(&self.som)),
            ("texto", Dtype::U8, 1, self.texto.clone().into_bytes()),
        ];
        guardar(&tabelas, arquivo)
    }
    fn abrir(arquivo: &Path) -> Result<Self> {
        let bytes = fs::read(arquivo)?;
        let tabelas = SafeTensors::deserialize(&bytes)?;
        let i = Self {
            som: decimais(&tabelas, "som")?,
            texto: String::from_utf8(tabelas.tensor("texto")?.data().to_vec())?,
        };
        ensure!(
            !i.som.is_empty() && i.som.len().is_multiple_of(BLOCO) && !i.texto.is_empty(),
            "O arquivo da voz está estragado."
        );
        Ok(i)
    }
}
