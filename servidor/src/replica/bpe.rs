//! Junta letras nos símbolos que os modelos leem (Byte Pair Encoding).
use super::*;

pub struct Bpe {
    pub ids: HashMap<String, i64>,
    fusoes: HashMap<String, usize>,
}
impl Bpe {
    pub fn novo(ids: HashMap<String, i64>, fusoes: Vec<String>) -> Self {
        Self {
            ids,
            fusoes: fusoes.into_iter().zip(0..).collect(),
        }
    }
    /// Lê um `tokenizer.json` da Hugging Face.
    pub fn abrir(caminho: &Path) -> Result<Self> {
        #[derive(Deserialize)]
        struct Modelo {
            vocab: HashMap<String, i64>,
            merges: Vec<String>,
        }
        #[derive(Deserialize)]
        struct Arquivo {
            model: Modelo,
        }
        let Arquivo { model } = serde_json::from_slice(&fs::read(caminho)?)?;
        Ok(Self::novo(model.vocab, model.merges))
    }
    pub fn separar(&self, palavra: &str) -> Vec<String> {
        let mut partes: Vec<String> = palavra.chars().map(String::from).collect();
        // Junta sempre o par que o treino juntou primeiro.
        while let Some((_, i)) = partes
            .windows(2)
            .enumerate()
            .filter_map(|(i, p)| Some((*self.fusoes.get(&p.join(" "))?, i)))
            .min()
        {
            let segunda = partes.remove(i + 1);
            partes[i].push_str(&segunda);
        }
        partes
    }
}
