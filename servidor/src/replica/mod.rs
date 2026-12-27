//! Fala em português do Brasil com o timbre de uma gravação, pelo Chatterbox
//! Multilingual pt-BR da Resemble AI (MIT). Roda em um processo próprio.
use super::*;
use anyhow::ensure;
use safetensors::{Dtype, SafeTensors, tensor::TensorView};
use std::path::Path;

pub mod conversao;
mod gerador;
mod leitura;
mod ritmo;

pub use gerador::executar;

/// Subpasta dos arquivos deste modelo na pasta de modelos.
pub const PASTA: &str = "chatterbox-pt-br";
/// Tamanho dos vetores internos do modelo de linguagem.
pub const LARGURA: usize = 1024;
/// Vetores que descrevem a voz: um do locutor, 32 da fala e um da expressão.
pub const CONDICAO: usize = 34;

/// Um pedido ao processo de síntese.
#[derive(Deserialize, Serialize)]
pub struct Pedido {
    pub voz: PathBuf,
    pub texto: String,
    pub ritmo: f32,
}

/// Tudo o que o modelo precisa saber sobre uma voz.
pub struct Identidade {
    pub condicao: Vec<f32>,
    pub tokens: Vec<i64>,
    pub mel: Vec<f32>,
    pub timbre: Vec<f32>,
}
impl Identidade {
    pub fn gravar(&self, arquivo: &Path) -> Result<()> {
        let em_bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        let tokens: Vec<_> = self.tokens.iter().flat_map(|x| x.to_le_bytes()).collect();
        let partes = [
            ("condicao", Dtype::F32, LARGURA, em_bytes(&self.condicao)),
            ("tokens", Dtype::I64, 1, tokens),
            ("mel", Dtype::F32, 80, em_bytes(&self.mel)),
            ("timbre", Dtype::F32, 192, em_bytes(&self.timbre)),
        ];
        let tensores = partes
            .iter()
            .map(|(nome, tipo, largura, bytes)| {
                let linhas = bytes.len() / (largura * tipo.bitsize() / 8);
                Ok((
                    *nome,
                    TensorView::new(*tipo, vec![linhas, *largura], bytes)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(safetensors::serialize_to_file(tensores, None, arquivo)?)
    }
    fn abrir(arquivo: &Path) -> Result<Self> {
        let bytes = fs::read(arquivo)?;
        let partes = SafeTensors::deserialize(&bytes)?;
        let f32s = |nome: &str| -> Result<Vec<f32>> {
            let t = partes.tensor(nome)?;
            ensure!(t.dtype() == Dtype::F32);
            Ok(vozes::decimais(t.data()))
        };
        let tokens = partes.tensor("tokens")?.data().as_chunks::<8>().0.iter();
        let i = Self {
            condicao: f32s("condicao")?,
            tokens: tokens.map(|b| i64::from_le_bytes(*b)).collect(),
            mel: f32s("mel")?,
            timbre: f32s("timbre")?,
        };
        ensure!(
            i.condicao.len() == CONDICAO * LARGURA
                && i.timbre.len() == 192
                && i.mel.len() == i.tokens.len() * 160
                && i.tokens.iter().all(|t| (0..gerador::INICIO).contains(t)),
            "O arquivo da voz está estragado."
        );
        Ok(i)
    }
}
