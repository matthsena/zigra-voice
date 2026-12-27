//! Chatterbox Multilingual pt-BR, da Resemble AI (MIT).
use super::*;

pub mod conversao;
mod gerador;
mod leitura;

pub use gerador::executar;

/// Tamanho dos vetores internos do modelo de linguagem.
pub const LARGURA: usize = 1024;
/// Vetores que descrevem a voz: um do locutor, 32 da fala e um da expressão.
pub const CONDICAO: usize = 34;

/// Tudo o que o modelo precisa saber sobre uma voz.
pub struct Identidade {
    pub condicao: Vec<f32>,
    pub tokens: Vec<i64>,
    pub mel: Vec<f32>,
    pub timbre: Vec<f32>,
}
impl Identidade {
    pub fn gravar(&self, arquivo: &Path) -> Result<()> {
        let tokens = self.tokens.iter().flat_map(|x| x.to_le_bytes()).collect();
        let tabelas = [
            ("condicao", Dtype::F32, LARGURA, em_bytes(&self.condicao)),
            ("tokens", Dtype::I64, 1, tokens),
            ("mel", Dtype::F32, 80, em_bytes(&self.mel)),
            ("timbre", Dtype::F32, 192, em_bytes(&self.timbre)),
        ];
        guardar(&tabelas, arquivo)
    }
    fn abrir(arquivo: &Path) -> Result<Self> {
        let bytes = fs::read(arquivo)?;
        let tabelas = SafeTensors::deserialize(&bytes)?;
        let i = Self {
            condicao: decimais(&tabelas, "condicao")?,
            tokens: inteiros(tabelas.tensor("tokens")?.data()),
            mel: decimais(&tabelas, "mel")?,
            timbre: decimais(&tabelas, "timbre")?,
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
