//! Testes de ponta a ponta do executável, com os modelos reais e dados descartáveis.
//! Rode com `cargo test --workspace -- --include-ignored`.
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use ureq::http::{HeaderMap, Request};

struct Api {
    processo: Child,
    porta: u16,
    pasta: tempfile::TempDir,
    agente: ureq::Agent,
}
impl Drop for Api {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

/// Com `ZIGRA_DISPOSITIVO=cuda`, os mesmos testes usam a placa de vídeo.
fn dispositivo() -> String {
    std::env::var("ZIGRA_DISPOSITIVO").unwrap_or("cpu".into())
}

/// Os testes simultâneos dividem um servidor; o último a sair o encerra.
fn api() -> Arc<Api> {
    static ATUAL: Mutex<Weak<Api>> = Mutex::new(Weak::new());
    let mut atual = ATUAL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(api) = atual.upgrade() {
        return api;
    }
    let pasta = tempfile::tempdir().unwrap();
    let mut processo = Command::new(env!("CARGO_BIN_EXE_zigra-voice"))
        // O executável não depende da pasta do projeto.
        .current_dir(pasta.path())
        .env("SUPER_VOZ_DADOS", pasta.path().join("dados"))
        .env("SUPER_VOZ_VOZES", pasta.path().join("vozes"))
        .env("ZIGRA_DISPOSITIVO", dispositivo())
        .env("PORT", "0")
        // Sem PATH, o servidor não tem como chamar programas externos.
        .env("PATH", "/nenhum")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let porta = BufReader::new(processo.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|l| {
            l.strip_prefix("Zigra Voice: http://localhost:")?
                .parse()
                .ok()
        })
        .expect("O servidor não iniciou.");
    let agente = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let api = Arc::new(Api {
        processo,
        porta,
        pasta,
        agente,
    });
    *atual = Arc::downgrade(&api);
    api
}

impl Api {
    #[track_caller]
    fn pedir(
        &self,
        metodo: &str,
        rota: &str,
        headers: &[(&str, &str)],
        dados: Option<Vec<u8>>,
        status: u16,
    ) -> (Vec<u8>, HeaderMap) {
        self.requisitar(metodo, &format!("/api{rota}"), headers, dados, status)
    }
    #[track_caller]
    fn requisitar(
        &self,
        metodo: &str,
        caminho: &str,
        headers: &[(&str, &str)],
        dados: Option<Vec<u8>>,
        status: u16,
    ) -> (Vec<u8>, HeaderMap) {
        let mut req = Request::builder()
            .method(metodo)
            .uri(format!("http://127.0.0.1:{}{caminho}", self.porta));
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let mut res = match dados {
            Some(d) => self.agente.run(req.body(d).unwrap()),
            None => self.agente.run(req.body(()).unwrap()),
        }
        .unwrap();
        let corpo = res
            .body_mut()
            .with_config()
            .limit(200 << 20)
            .read_to_vec()
            .unwrap();
        assert_eq!(
            res.status().as_u16(),
            status,
            "{metodo} {caminho}: {}",
            String::from_utf8_lossy(&corpo[..corpo.len().min(300)])
        );
        (corpo, res.headers().clone())
    }
    #[track_caller]
    fn ler(&self, rota: &str) -> Vec<u8> {
        self.pedir("GET", rota, &[], None, 200).0
    }
    #[track_caller]
    fn objeto(&self, rota: &str) -> Value {
        serde_json::from_slice(&self.ler(rota)).unwrap()
    }
    #[track_caller]
    fn enviar(&self, metodo: &str, rota: &str, dados: &Value, status: u16) -> Value {
        let json = [("Content-Type", "application/json")];
        let corpo = Some(serde_json::to_vec(dados).unwrap());
        let (r, _) = self.pedir(metodo, rota, &json, corpo, status);
        serde_json::from_slice(&r).unwrap()
    }
    #[track_caller]
    fn apagar(&self, rota: &str, status: u16) {
        self.pedir("DELETE", rota, &[], None, status);
    }
    #[track_caller]
    fn falar(&self, pedido: Value) -> (Vec<u8>, HeaderMap) {
        self.pedir(
            "POST",
            "/v1/audio/speech",
            &[("Content-Type", "application/json")],
            Some(serde_json::to_vec(&pedido).unwrap()),
            200,
        )
    }
    #[track_caller]
    fn gerar(&self, texto: &str) -> (String, Value, Vec<u8>) {
        let fala = self.enviar("POST", "/geracoes", &json!({"texto": texto}), 201);
        let rota = format!("/geracoes/{}", fala["id"].as_str().unwrap());
        let (vivo, h) = self.pedir("GET", &format!("{rota}/ao-vivo"), &[], None, 200);
        assert_eq!(h["content-type"], "audio/mpeg");
        assert!(vivo.starts_with(b"\xff"));
        let pronta = self.objeto(&rota);
        assert_eq!(pronta["estado"], "pronta");
        let picos = pronta["picos"].as_array().unwrap();
        assert!(picos.iter().any(|p| p.as_f64().unwrap() > 0.));
        (rota, pronta, vivo)
    }
    #[track_caller]
    fn clonar(&self, nome: &str, autorizado: bool, audio: &[u8], status: u16) -> Value {
        let mut dados = format!(
            "--zigra\r\nContent-Disposition: form-data; name=\"autorizado\"\r\n\r\n{autorizado}\r\n\
             --zigra\r\nContent-Disposition: form-data; name=\"nome\"\r\n\r\n{nome}\r\n\
             --zigra\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"teste\"\r\n\r\n"
        )
        .into_bytes();
        dados.extend_from_slice(audio);
        dados.extend_from_slice(b"\r\n--zigra--\r\n");
        let tipo = [("Content-Type", "multipart/form-data; boundary=zigra")];
        let (r, _) = self.pedir("POST", "/vozes/clonar", &tipo, Some(dados), status);
        serde_json::from_slice(&r).unwrap()
    }
}

fn na_url(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}
/// Duração de um WAV mono de 16 bits a 24 kHz.
#[track_caller]
fn duracao(wav: &[u8]) -> f64 {
    let u32_em = |i: usize| u32::from_le_bytes(wav[i..i + 4].try_into().unwrap());
    assert!(wav.starts_with(b"RIFF") && &wav[8..16] == b"WAVEfmt ");
    assert_eq!((u32_em(20), u32_em(24)), (0x1_0001, 24_000));
    assert_eq!(u32_em(40) as usize, wav.len() - 44);
    (wav.len() - 44) as f64 / 48_000.
}
#[track_caller]
fn perto(a: f64, b: f64, tolerancia: f64) {
    assert!((a - b).abs() <= tolerancia, "{a} != {b}");
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn protecao_local() {
    let api = api();
    for h in [
        ("Origin", "https://example.org"),
        ("Origin", "null"),
        ("Sec-Fetch-Site", "cross-site"),
    ] {
        api.pedir("GET", "/vozes", &[h], None, 403);
    }
    api.pedir("GET", "/vozes", &[("Host", "example.org")], None, 400);
    let origem = format!("http://127.0.0.1:{}", api.porta);
    let (_, h) = api.pedir("GET", "/vozes", &[("Origin", &origem)], None, 200);
    assert_eq!(h["cache-control"], "no-store");
    let csp = h["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("frame-ancestors 'none'"));
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn validacao() {
    let api = api();
    for pedido in [
        json!({"texto": "..."}),
        json!({"texto": "[pausa 2s] 😀 https://a.b/c"}),
        json!({"texto": "oi", "voz": "inexistente"}),
        json!({"texto": "oi", "velocidade": 10}),
        json!({"texto": "oi", "idioma": "xx"}),
    ] {
        let erro = api.enviar("POST", "/geracoes", &pedido, 400);
        assert!(!erro["detail"].as_str().unwrap().is_empty());
    }
    let pedido = json!({"input": "oi", "voice": "inexistente"});
    let erro = api.enviar("POST", "/v1/audio/speech", &pedido, 400);
    let mensagem = erro["error"]["message"].as_str().unwrap();
    assert!(mensagem.contains("inexistente"));
    let longo = json!({"texto": "a".repeat(1_000_001)});
    api.enviar("POST", "/projetos", &longo, 400);
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn fala_ao_vivo_download_e_busca() {
    let api = api();
    let (rota, fala, vivo) = api.gerar("Água limpa. [pausa 0,4s] Cem por cento!");
    let wav = api.ler(&format!("{rota}/audio"));
    perto(duracao(&wav), fala["duracao"].as_f64().unwrap(), 1e-6);
    let audio = format!("{rota}/audio");
    let (parcial, _) = api.pedir("GET", &audio, &[("Range", "bytes=0-9")], None, 206);
    assert_eq!(parcial, wav[..10]);
    let anexo = format!("{audio}?formato=mp3&anexo=true");
    let (mp3, h) = api.pedir("GET", &anexo, &[], None, 200);
    assert_eq!(vivo, mp3);
    let disposicao = h["content-disposition"].to_str().unwrap();
    assert!(disposicao.contains("attachment"));
    let ids = |v: Value| -> Vec<Value> {
        let lista = v.as_array().unwrap();
        lista.iter().map(|f| f["id"].clone()).collect()
    };
    assert_eq!(
        ids(api.objeto("/geracoes?busca=AGUA")),
        [fala["id"].clone()]
    );
    let (_, outra, _) = api.gerar("100% de sol.");
    assert_eq!(
        ids(api.objeto("/geracoes?busca=0%25")),
        [outra["id"].clone()]
    );
    let pagina = format!("/geracoes?busca=agua&limite=1&antes={}", outra["criada"]);
    assert_eq!(ids(api.objeto(&pagina)), [fala["id"].clone()]);
    api.apagar(&format!("{rota}?cancelar=true"), 409);
    api.apagar(&rota, 204);
    api.pedir("GET", &audio, &[], None, 404);
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn cancelamento() {
    let api = api();
    let texto = "Esta é uma narração longa. ".repeat(300);
    let fala = api.enviar("POST", "/geracoes", &json!({"texto": texto}), 201);
    let id = fala["id"].as_str().unwrap();
    api.apagar(&format!("/geracoes/{id}?cancelar=true"), 204);
    api.gerar("Outra fala.");
    api.pedir("GET", &format!("/geracoes/{id}"), &[], None, 404);
    let arquivo = api.pasta.path().join(format!("dados/falas/{id}.wav"));
    assert!(!arquivo.exists());
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn biblioteca_e_mistura() {
    let api = api();
    let todas = api.objeto("/vozes");
    let prontas: HashMap<_, _> = todas
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["tipo"] == "pronta")
        .map(|v| (v["id"].as_str().unwrap(), v))
        .collect();
    assert_eq!(prontas.len(), 55);
    let partes = [("pf_dora", 0.75), ("af_heart", 0.25)];
    let mut dados = json!({
        "nome": "Tia  Nena",
        "partes": partes.map(|(voz, peso)| json!({"voz": voz, "peso": peso})),
    });
    let voz = api.enviar("POST", "/vozes/misturar", &dados, 201);
    assert_eq!(voz["nome"], "Tia Nena");
    for (i, componente) in voz["assinatura"].as_array().unwrap().iter().enumerate() {
        let esperado: f64 = partes
            .iter()
            .map(|(v, peso)| prontas[v]["assinatura"][i].as_f64().unwrap() * peso)
            .sum();
        perto(componente.as_f64().unwrap(), esperado, 0.002);
    }
    dados["nome"] = json!("tia nena");
    api.enviar("POST", "/vozes/misturar", &dados, 400);
    let id = na_url(voz["id"].as_str().unwrap());
    let rota = format!("/vozes/amostra?voz={id}&texto=Bom%20dia.");
    let amostra = api.ler(&rota);
    let (trecho, _) = api.pedir("GET", &rota, &[("Range", "bytes=5-9")], None, 206);
    assert_eq!(amostra[5..10], trecho);
    api.apagar(&format!("/vozes?voz={id}"), 204);
    api.apagar("/vozes?voz=pf_dora", 400);
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn clonagem() {
    let api = api();
    // O modelo das vozes clonadas é baixado em segundo plano.
    let modelo = loop {
        let estado = &api.objeto("/saude")["clonagem"];
        assert_eq!(estado["erro"], "");
        if estado["pronta"] == true {
            break estado["modelo"].clone();
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    let extensao = if modelo == "VoxCPM2" { "vox2" } else { "fala" };
    let detalhe = |v: Value| v["detail"].as_str().unwrap().to_owned();
    assert!(detalhe(api.clonar("Clone", false, b"x", 400)).contains("autorização"));
    assert!(detalhe(api.clonar("Clone", true, b"x", 400)).contains("ler esse áudio"));
    let texto = "O sol nasceu sobre a cidade de Ur. ".repeat(4);
    let gravar = |texto: &str, formato: &str| {
        let pedido = json!({"input": texto, "voice": "pm_alex", "response_format": formato});
        api.falar(pedido).0
    };
    let wav = gravar(&texto, "wav");
    let curto = gravar("Bom dia.", "wav");
    assert!(detalhe(api.clonar("Clone", true, &curto, 400)).contains("5 segundos"));
    let mut mudo = wav.clone();
    mudo[44..].fill(0);
    assert!(detalhe(api.clonar("Clone", true, &mudo, 400)).contains("quase muda"));

    // O mesmo som em WAV e MP3 resulta em vozes parecidas e utilizáveis.
    let mut vozes = vec![];
    for (nome, audio) in [("Do Wav", wav), ("Do Mp3", gravar(&texto, "mp3"))] {
        let voz = api.clonar(nome, true, &audio, 201);
        assert_eq!(voz["tipo"], "clonada");
        assert_eq!(voz["tem_gravacao"], true);
        let id = na_url(nome);
        let gravacao = api.ler(&format!("/vozes/gravacao?voz={id}"));
        assert!(gravacao.starts_with(b"RIFF"));
        assert_eq!(gravacao[24..28], 44_100u32.to_le_bytes());
        let pedido = json!({"input": "Bom dia.", "voice": nome, "response_format": "wav"});
        // Uma voz antiga, sem identidade, é atualizada ao falar.
        let arquivo = |ext| api.pasta.path().join(format!("vozes/{nome}.{ext}"));
        let identidade = fs::read(arquivo(extensao)).unwrap();
        fs::remove_file(arquivo(extensao)).unwrap();
        let segundos = duracao(&api.falar(pedido).0);
        assert!((0.3..4.).contains(&segundos), "{segundos}");
        assert_eq!(api.objeto("/saude")["modelo"], modelo);
        if modelo == "VoxCPM2" {
            let pedido = json!({"input": "Hello, world!", "voice": nome, "language": "en-us", "response_format": "wav"});
            let segundos = duracao(&api.falar(pedido).0);
            assert!((0.3..4.).contains(&segundos), "{segundos}");
            assert_eq!(api.objeto("/saude")["modelo"], modelo);
        }
        assert_eq!(fs::read(arquivo(extensao)).unwrap().len(), identidade.len());
        for ext in ["npy", "wav", extensao] {
            // Só o dono lê as vozes.
            let modo = fs::metadata(arquivo(ext)).unwrap().permissions().mode();
            assert_eq!(modo & 0o077, 0);
        }
        vozes.push(fs::read(arquivo("npy")).unwrap());
        api.apagar(&format!("/vozes?voz={id}"), 204);
        assert!(!arquivo(extensao).exists());
    }
    let timbres = vozes.iter().map(|v| {
        let linha = &v[128..128 + 128 * 4];
        let numeros = linha
            .chunks(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()));
        numeros.map(f64::from).collect::<Vec<_>>()
    });
    let [a, b] = timbres.collect::<Vec<_>>().try_into().unwrap();
    let escalar = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let semelhanca = escalar(&a, &b) / (escalar(&a, &a) * escalar(&b, &b)).sqrt();
    assert!(semelhanca > 0.99, "{semelhanca}");
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn idiomas_e_formatos() {
    let api = api();
    for (idioma, texto) in [
        ("pt-br", "Olá, mundo!"),
        ("en-us", "Hello, world!"),
        ("en-gb", "Hello, world!"),
        ("es", "¡Hola, mundo!"),
        ("fr-fr", "Bonjour le monde !"),
        ("it", "Ciao, mondo!"),
        ("hi", "नमस्ते दुनिया।"),
    ] {
        let pedido = json!({"input": texto, "language": idioma, "response_format": "wav"});
        let segundos = duracao(&api.falar(pedido).0);
        assert!((0.4..5.).contains(&segundos), "{idioma}: {segundos}");
    }
    for (formato, tipo) in [("mp3", "audio/mpeg"), ("pcm", "audio/pcm")] {
        let pedido =
            json!({"input": "Fala avulsa.", "voice": "pf_dora", "response_format": formato});
        let (som, h) = api.falar(pedido);
        assert_eq!(h["content-type"], tipo);
        assert!(som.len() > 1000);
    }
    // Falas avulsas não entram no histórico.
    assert_eq!(api.objeto("/geracoes?busca=avulsa"), json!([]));
    assert_eq!(api.objeto("/saude")["na_placa"], dispositivo() != "cpu");
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn projeto_versoes_e_exportacao() {
    let api = api();
    let texto = json!({"texto": "Primeiro.\n\nSegundo."});
    let mut p = api.enviar("POST", "/projetos", &texto, 201);
    assert_eq!(p["blocos"].as_array().unwrap().len(), 2);
    let rota = format!("/projetos/{}", p["id"].as_str().unwrap());
    let (gerar, audio) = (format!("{rota}/gerar"), format!("{rota}/audio"));
    api.pedir("GET", &audio, &[], None, 409);
    p["titulo"] = json!("Conto");
    let versao = api.enviar("PUT", &rota, &p, 200);
    assert_eq!(api.enviar("PUT", &rota, &p, 200), versao);
    let mut conflito = p.clone();
    conflito["titulo"] = json!("Outra aba");
    api.enviar("PUT", &rota, &conflito, 409);
    api.enviar("POST", &gerar, &json!({"mudado": p["mudado"]}), 409);
    let feito = api.enviar("POST", &gerar, &versao, 200);
    let geracoes = feito["geracoes"].as_object().unwrap();
    assert_eq!(geracoes.len(), 2);
    for id in geracoes.values() {
        api.ler(&format!("/geracoes/{}/ao-vivo", id.as_str().unwrap()));
    }
    let mut salvo = api.objeto(&rota);
    let falas = salvo["falas"].as_object().unwrap().values();
    let soma: f64 = falas.map(|f| f["duracao"].as_f64().unwrap()).sum();
    let wav = api.ler(&format!("{audio}?formato=wav"));
    perto(duracao(&wav), soma + 0.6, 1e-6);
    assert!(
        api.ler(&format!("{audio}?formato=mp3"))
            .starts_with(b"\xff")
    );
    let nada = api.enviar("POST", &gerar, &json!({}), 200);
    assert_eq!(nada["falas"], json!({}));
    salvo["blocos"][0]["texto"] = json!("Uma alteração.");
    api.enviar("PUT", &rota, &salvo, 200);
    api.pedir("GET", &audio, &[], None, 409);
    let novas = api.enviar("POST", &gerar, &json!({}), 200);
    let novas = novas["falas"].as_object().unwrap();
    assert_eq!(novas.len(), 1);
    let id = novas.keys().next().unwrap();
    api.ler(&format!("/geracoes/{id}/ao-vivo"));
    api.apagar(&rota, 204);
    api.pedir("GET", &rota, &[], None, 404);
}

#[test]
#[ignore = "baixa os modelos; use --include-ignored"]
fn site_embutido() {
    let api = api();
    let pagina = |rota: &str, headers: &[(&str, &str)], status| {
        api.requisitar("GET", rota, headers, None, status)
    };
    for rota in ["/", "/estudio/abc", "/vozes", "/api-local"] {
        assert!(pagina(rota, &[], 200).0.starts_with(b"<!doctype html>"));
    }
    // A ponte precisa saber sozinha onde está o WebAssembly.
    let ponte = String::from_utf8(pagina("/static/pkg/zigra_web.js", &[], 200).0).unwrap();
    assert!(ponte.contains("new URL('zigra_web_bg.wasm', import.meta.url)"));
    let wasm = "/static/pkg/zigra_web_bg.wasm";
    let (inteiro, h) = pagina(wasm, &[], 200);
    assert!(inteiro.starts_with(b"\0asm"));
    assert_eq!(h["content-type"], "application/wasm");
    let (gzip, g) = pagina(wasm, &[("Accept-Encoding", "gzip, br")], 200);
    assert!(gzip.starts_with(b"\x1f\x8b") && gzip.len() < inteiro.len());
    assert_eq!(g["content-encoding"], "gzip");
    let etag = h["etag"].to_str().unwrap();
    assert!(pagina(wasm, &[("If-None-Match", etag)], 304).0.is_empty());
    pagina("/static/../Cargo.toml", &[], 404);
    pagina("/nada", &[], 404);
}
