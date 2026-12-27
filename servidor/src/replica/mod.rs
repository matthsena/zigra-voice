//! Fala em português com o timbre de uma gravação. Com uma placa de vídeo
//! capaz, pelo VoxCPM2; nas outras máquinas, pelo Chatterbox. Cada modelo roda
//! em um processo próprio.
use super::*;
use anyhow::ensure;
use safetensors::{Dtype, SafeTensors, tensor::TensorView};
use std::{
    f64::consts::TAU,
    hash::{BuildHasher, Hasher, RandomState},
    path::Path,
};

mod bpe;
pub mod chatterbox;
mod ritmo;
pub mod voxcpm;

/// O modelo que dá voz às gravações.
#[derive(Clone, Copy, PartialEq)]
pub enum Modelo {
    VoxCpm,
    Chatterbox,
}
impl Modelo {
    pub fn nome(self) -> &'static str {
        match self {
            Self::VoxCpm => "VoxCPM2",
            Self::Chatterbox => "Chatterbox",
        }
    }
    /// Subpasta dos arquivos na pasta de modelos.
    pub fn pasta(self) -> &'static str {
        match self {
            Self::VoxCpm => "voxcpm2",
            Self::Chatterbox => "chatterbox-pt-br",
        }
    }
    /// Extensão do arquivo que descreve cada voz.
    pub fn extensao(self) -> &'static str {
        match self {
            Self::VoxCpm => "vox2",
            Self::Chatterbox => "fala",
        }
    }
    pub fn da_extensao(extensao: &str) -> Option<Self> {
        [Self::VoxCpm, Self::Chatterbox]
            .into_iter()
            .find(|m| m.extensao() == extensao)
    }
    /// Opção do executável que abre o processo de síntese.
    pub fn modo(self) -> &'static str {
        match self {
            Self::VoxCpm => "--continuar",
            Self::Chatterbox => "--replicar",
        }
    }
}

/// Um pedido ao processo de síntese.
#[derive(Deserialize, Serialize)]
pub struct Pedido {
    pub voz: PathBuf,
    pub texto: String,
    pub ritmo: f32,
}

/// Uma tabela do arquivo da voz: nome, tipo, largura e conteúdo.
type Tabela<'a> = (&'a str, Dtype, usize, Vec<u8>);

fn em_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn inteiros(bytes: &[u8]) -> Vec<i64> {
    let octetos = bytes.as_chunks::<8>().0;
    octetos.iter().map(|b| i64::from_le_bytes(*b)).collect()
}
fn guardar(tabelas: &[Tabela], arquivo: &Path) -> Result<()> {
    let tensores = tabelas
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
fn decimais(tabelas: &SafeTensors, nome: &str) -> Result<Vec<f32>> {
    let t = tabelas.tensor(nome)?;
    ensure!(t.dtype() == Dtype::F32);
    Ok(vozes::decimais(t.data()))
}

/// Números aleatórios (SplitMix64). Gerar de novo dá outra leitura do texto.
struct Sorteio(u64);
impl Sorteio {
    fn novo() -> Self {
        Self(RandomState::new().build_hasher().finish())
    }
    fn proximo(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Distribuição normal, por Box e Muller.
    fn normal(&mut self) -> f32 {
        let raio = (-2. * (1. - self.proximo()).ln()).sqrt();
        (raio * (TAU * self.proximo()).cos()) as f32
    }
}
