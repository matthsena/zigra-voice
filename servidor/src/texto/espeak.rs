//! A API C do eSpeak NG guarda a voz e o último resultado em estado global.
//! Toda chamada, inclusive a cópia dos fonemas, ocorre sob uma única trava.
use super::*;
use anyhow::{Context, ensure};
use libloading::Library;
use parking_lot::Mutex;
use std::{
    env,
    ffi::{CStr, CString, c_char, c_int, c_void},
};

type Iniciar = unsafe extern "C" fn(c_int, c_int, *const c_char, c_int) -> c_int;
type Selecionar = unsafe extern "C" fn(*const c_char) -> c_int;
type Converter = unsafe extern "C" fn(*mut *const c_void, c_int, c_int) -> *const c_char;

struct Espeak {
    _lib: Library,
    selecionar: Selecionar,
    converter: Converter,
    idioma: String,
}

impl Espeak {
    fn abrir() -> Result<Self> {
        let lib =
            env::var_os("PHONEMIZER_ESPEAK_LIBRARY").unwrap_or_else(|| "libespeak-ng.so.1".into());
        let dados = env::var_os("PHONEMIZER_ESPEAK_DATA_PATH")
            .map(|s| CString::new(s.as_encoded_bytes()))
            .transpose()?;
        if let Some(dir) = &dados {
            ensure!(
                dir.as_bytes().len() < 160,
                "Caminho muito longo para o eSpeak NG"
            );
        }
        // SAFETY: assinaturas de speak_lib.h; a biblioteca é mantida viva pelos
        // mesmos dados que contêm os ponteiros. Modo síncrono, sem saída de som.
        unsafe {
            let lib = Library::new(lib).context("Não foi possível carregar o eSpeak NG")?;
            let iniciar = *lib.get::<Iniciar>(b"espeak_Initialize\0")?;
            let selecionar = *lib.get::<Selecionar>(b"espeak_SetVoiceByName\0")?;
            let converter = *lib.get::<Converter>(b"espeak_TextToPhonemes\0")?;
            let dir = dados.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
            ensure!(
                iniciar(2, 0, dir, 0x8000) > 0,
                "Falha ao abrir os dicionários do eSpeak NG"
            );
            Ok(Self {
                _lib: lib,
                selecionar,
                converter,
                idioma: String::new(),
            })
        }
    }

    fn trecho(&self, t: &str, saida: &mut String) -> Result<()> {
        if t.is_empty() {
            return Ok(());
        }
        let texto = CString::new(t.replace('\0', " "))?;
        let mut ptr = texto.as_ptr().cast::<c_void>();
        // UTF-8, IPA com ligadura entre os componentes de um mesmo som.
        const IPA: i32 = 2 | 0x80 | (0x361 << 8);
        let mut partes = Vec::new();
        while !ptr.is_null() {
            let anterior = ptr;
            // SAFETY: texto é terminado por NUL e permanece vivo até o fim do laço.
            // O eSpeak atualiza ptr para o próximo trecho ou NULL.
            let p = unsafe { (self.converter)(&mut ptr, 1, IPA) };
            ensure!(
                !p.is_null() && ptr != anterior,
                "Falha ao processar os fonemas"
            );
            // SAFETY: resultado UTF-8 terminado em NUL, válido até a próxima chamada.
            let s = unsafe { CStr::from_ptr(p) }.to_str()?.trim();
            if !s.is_empty() {
                partes.push(s.to_owned());
            }
        }
        let bruto = partes
            .join(" ")
            .replace(['\n', '\r'], " ")
            .replace("_ ", " ");
        let sem_idioma = re!(r"\([^()]*\)").replace_all(&bruto, "");
        saida.push_str(&sem_idioma.split_whitespace().collect::<Vec<_>>().join(" "));
        Ok(())
    }

    // Aspas e parênteses podem mudar a tonicidade se isolarmos cada palavra.
    // Lê também a frase inteira e recoloca as marcas quando o alinhamento é exato.
    fn contexto(&self, t: &str, saida: &mut String) -> Result<()> {
        let sinais = re!(r#"\s*["«»“”(){}\[\]](?:["«»“”(){}\[\]]|\s)*"#);
        if !sinais.is_match(t) {
            return self.trecho(t, saida);
        }
        let partes: Vec<_> = sinais.split(t).collect();
        let mut isoladas = Vec::new();
        for p in &partes {
            let mut s = String::new();
            self.trecho(p, &mut s)?;
            isoladas.push(s);
        }
        if partes.iter().filter(|p| !p.is_empty()).count() > 1 {
            let frase = partes
                .iter()
                .copied()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let mut ipa = String::new();
            self.trecho(&frase, &mut ipa)?;
            let mut palavras = ipa.split_whitespace();
            let contagens: Vec<_> = isoladas
                .iter()
                .map(|p| p.split_whitespace().count())
                .collect();
            if palavras.clone().count() == contagens.iter().sum::<usize>()
                && partes
                    .iter()
                    .zip(&contagens)
                    .all(|(p, &n)| p.is_empty() || n > 0)
            {
                for (p, n) in isoladas.iter_mut().zip(contagens) {
                    *p = palavras.by_ref().take(n).collect::<Vec<_>>().join(" ");
                }
            }
        }
        saida.push_str(&isoladas[0]);
        for (i, m) in sinais.find_iter(t).enumerate() {
            if isoladas[i].is_empty() && !partes[i].is_empty() {
                sem_espaco(saida);
            }
            saida.push_str(m.as_str());
            saida.push_str(&isoladas[i + 1]);
        }
        Ok(())
    }

    fn ler(&mut self, t: &str, idioma: &str) -> Result<String> {
        if self.idioma != idioma {
            let nome = CString::new(match idioma {
                "en-gb" => "gmw/en",
                "en-us" => "gmw/en-US",
                "pt-br" => "roa/pt-BR",
                "es" => "roa/es",
                "fr-fr" => "roa/fr",
                "it" => "roa/it",
                "hi" => "inc/hi",
                _ => anyhow::bail!("Idioma indisponível: {idioma}"),
            })?;
            // SAFETY: ponteiro válido para um identificador terminado em NUL.
            ensure!(
                unsafe { (self.selecionar)(nome.as_ptr()) } == 0,
                "Idioma indisponível: {idioma}"
            );
            self.idioma = idioma.to_owned();
        }
        let mut saida = String::new();
        let mut inicio = 0;
        // A pontuação pertence à Kokoro. Mantenha separadores decimais no número.
        for (i, c) in t.char_indices() {
            if !";:,.!?¡¿—…".contains(c)
                || (matches!(c, ',' | '.')
                    && t[..i].ends_with(|x: char| x.is_ascii_digit())
                    && t[i + 1..].starts_with(|x: char| x.is_ascii_digit()))
            {
                continue;
            }
            let parte = &t[inicio..i];
            if parte.starts_with(' ') && inicio > 0 {
                saida.push(' ');
            }
            let antes = saida.len();
            self.contexto(parte.trim(), &mut saida)?;
            if !parte.trim().is_empty() {
                if saida.len() == antes {
                    sem_espaco(&mut saida);
                }
                if parte.ends_with(' ') {
                    saida.push(' ');
                }
            }
            saida.push(c);
            inicio = i + c.len_utf8();
        }
        if t[inicio..].starts_with(' ') && inicio > 0 {
            saida.push(' ');
        }
        self.contexto(t[inicio..].trim(), &mut saida)?;
        Ok(saida.trim().to_owned())
    }
}

/// Um símbolo que não se fala, entre dois sinais, não deixa espaço sobrando.
fn sem_espaco(s: &mut String) {
    if s.ends_with(' ') {
        s.pop();
    }
}

pub(super) fn fonemas(t: &str, idioma: &str) -> Result<String> {
    static MOTOR: Mutex<Option<Espeak>> = Mutex::new(None);
    let mut s = {
        let mut motor = MOTOR.lock();
        if motor.is_none() {
            *motor = Some(Espeak::abrir()?);
        }
        motor.as_mut().unwrap().ler(t, idioma)?
    };
    // Conversões de IPA para os símbolos usados no treino da Kokoro (Misaki).
    let ingles = idioma.starts_with("en-");
    for (a, b) in [
        ("a͡ɪ", "I"),
        ("a͡ʊ", "W"),
        ("d͡ʒ", "ʤ"),
        ("e͡ɪ", "A"),
        ("o͡ʊ", "O"),
        ("ə͡ʊ", "Q"),
        ("t͡ʃ", "ʧ"),
        ("ɔ͡ɪ", "Y"),
    ] {
        s = s.replace(a, b);
    }
    if ingles {
        for (a, b) in [
            ("ʔˌn̩", "ʔn"),
            ("ʔn̩", "ʔn"),
            ("ə͡l", "ᵊl"),
            ("ʲo", "jo"),
            ("ʲə", "jə"),
            ("e͡ə", "ɛː"),
            ("e", "A"),
            ("ʲ", ""),
            ("ɚ", "əɹ"),
            ("r", "ɹ"),
            ("x", "k"),
            ("ç", "k"),
            ("ɐ", "ə"),
            ("ɬ", "l"),
            ("\u{303}", ""),
        ] {
            s = s.replace(a, b);
        }
        s = re!(r"(\S)\x{329}").replace_all(&s, "ᵊ$1").into_owned();
        if idioma == "en-gb" {
            s = s.replace("iə", "ɪə");
        } else {
            s = s
                .replace("ɜːɹ", "ɜɹ")
                .replace("ɜː", "ɜɹ")
                .replace("ɪə", "iə")
                .replace('ː', "")
                .replace('ɾ', "T")
                .replace('ʔ', "t");
        }
        Ok(s.replace('͡', "").replace('o', "ɔ"))
    } else {
        Ok(s.replace("d͡z", "ʣ")
            .replace("s͡s", "S")
            .replace("t͡s", "ʦ")
            .replace(['͡', '-'], ""))
    }
}
