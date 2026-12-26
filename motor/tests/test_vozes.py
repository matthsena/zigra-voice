import os
import threading

import av
import numpy as np
import pytest

from super_voz import vozes as modulo
from super_voz.vozes import PADRAO, TAXA_DA_GRAVACAO, VozInvalida, Vozes, ler_audio


@pytest.fixture
def vozes(pastas):
    return Vozes()


def test_lista_tem_as_54_e_a_padrao_primeiro(vozes):
    lista = vozes.lista()
    assert len(lista) == 55 and lista[0]["id"] == PADRAO and lista[1]["origem"] == "Português"
    assert all(len(v["assinatura"]) == 24 for v in lista)


def test_mistura_e_media_com_peso(vozes):
    dora, heart = vozes.achar("pf_dora"), vozes.achar("af_heart")
    assert np.allclose(vozes.achar("pf_dora*3 + af_heart*1"), dora * 0.75 + heart * 0.25, atol=1e-6)


def test_assinatura_da_mistura_e_a_mistura_das_assinaturas(vozes):
    # O site conta com isto para desenhar a mistura sem perguntar ao motor.
    partes = [np.array(vozes.assinatura(vozes.achar(v))) for v in ("pf_dora", "af_heart")]
    assert np.allclose(vozes.assinatura(vozes.achar(PADRAO)), sum(partes) / 2, atol=0.002)


@pytest.mark.parametrize("voz", ["", "ninguem", "../../etc/passwd", "pf_dora*x", "pf_dora*0", "pf_dora*-1", "pf_dora*nan", "pf_dora +"])
def test_voz_que_nao_existe(vozes, voz):
    with pytest.raises(VozInvalida):
        vozes.achar(voz)


def test_salvar_e_apagar_mistura(vozes):
    ficha = vozes.misturar("Tia  Nena", [{"voz": "pf_dora", "peso": 0.6}, {"voz": "bf_emma", "peso": 0.4}])
    assert ficha["nome"] == "Tia Nena" and ficha["tipo"] == "mistura" and len(ficha["partes"]) == 2
    assert np.allclose(vozes.achar("Tia Nena"), vozes.achar("pf_dora*0.6 + bf_emma*0.4"))
    assert (modulo.VOZES / "Tia Nena.npy").stat().st_mode & 0o077 == 0
    with pytest.raises(VozInvalida, match="Já existe"):
        vozes.misturar("tia nena", [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}])
    vozes.apagar("Tia Nena")
    assert not list(modulo.VOZES.iterdir())


def test_so_apaga_as_proprias(vozes, tmp_path):
    (tmp_path / "importante.npy").write_bytes(b"x")
    for voz in ("pf_dora", "../importante", PADRAO):
        with pytest.raises(VozInvalida):
            vozes.apagar(voz)
    assert (tmp_path / "importante.npy").exists()


@pytest.mark.parametrize("nome", ["", "  ", "***", "_", "---", "- -"])
def test_nome_ruim(vozes, nome):
    with pytest.raises(VozInvalida, match="nome"):
        vozes.misturar(nome, [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}])


@pytest.mark.parametrize(("som", "motivo"), [(np.ones(TAXA_DA_GRAVACAO * 2), "pelo menos 5"), (np.zeros(TAXA_DA_GRAVACAO * 8), "muda")])
def test_recusa_gravacao_ruim(vozes, monkeypatch, som, motivo):
    monkeypatch.setattr(modulo, "ler_audio", lambda _: som.astype(np.float32))
    monkeypatch.setattr(modulo, "criar_clone", lambda _: pytest.fail("não devia clonar"))
    with pytest.raises(VozInvalida, match=motivo):
        vozes.clonar("Ana", modulo.VOZES)


def test_clone_guarda_voz_e_gravacao(vozes, monkeypatch):
    monkeypatch.setattr(modulo, "ler_audio", lambda _: np.full(TAXA_DA_GRAVACAO * 6, 0.3, np.float32))
    monkeypatch.setattr(modulo, "criar_clone", lambda _: np.zeros((510, 1, 256), np.float32))
    ficha = vozes.clonar("Ana", modulo.VOZES)
    assert ficha["tipo"] == "clonada" and ficha["tem_gravacao"]
    assert sorted(p.name for p in modulo.VOZES.iterdir()) == ["Ana.npy", "Ana.wav"]


def test_nome_cortado_no_espaco_nao_estraga_a_lista(vozes):
    partes = [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}]
    assert vozes.misturar("a" * 39 + " bbb", partes)["nome"] == "a" * 39
    assert len(vozes.lista()) == 56


def test_criada_e_a_data_do_arquivo(vozes):
    partes = [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}]
    for nome, data in (("Bia", 1000), ("Rui", 2000)):
        vozes.misturar(nome, partes)
        os.utime(modulo.VOZES / f"{nome}.npy", (data, data))
    assert {v["id"]: v["criada"] for v in vozes.lista() if v["criada"]} == {"Bia": 1000, "Rui": 2000}
    assert vozes.criada("Bia*0.5 + pf_dora*0.5") == 1000 and vozes.criada("Bia*0.5 + Rui*0.5") == 2000
    assert [vozes.criada(v) for v in ("pf_dora", PADRAO, "ninguem", "", "../Bia")] == [0] * 5


def tom(segundos, taxa=TAXA_DA_GRAVACAO):
    return (np.sin(np.arange(int(segundos * taxa)) * 0.03) * 0.3).astype(np.float32)


def gravar(caminho, som, codec, taxa=TAXA_DA_GRAVACAO, canais="mono"):
    with av.open(str(caminho), "w") as saida:
        faixa = saida.add_stream(codec, rate=taxa, layout=canais)
        quadro = av.AudioFrame.from_ndarray(som.reshape(1, -1), format="flt", layout="mono")
        quadro.sample_rate = taxa
        conversor = av.AudioResampler(faixa.codec_context.format.name, canais, taxa)
        for pedaco in (*conversor.resample(quadro), *conversor.resample(None)):
            saida.mux(faixa.encode(pedaco))
        saida.mux(faixa.encode(None))
    return caminho


@pytest.fixture
def clonado(monkeypatch):
    """O som que chegou à clonagem, sem clonar de verdade."""
    sons = []
    monkeypatch.setattr(modulo, "criar_clone", lambda som: sons.append(som) or np.zeros((510, 1, 256), np.float32))
    return sons


@pytest.mark.parametrize(("nome", "codec"), [("a.webm", "libopus"), ("a.mp3", "libmp3lame"), ("a.wav", "pcm_s16le")])
def test_cinco_segundos_bastam(vozes, tmp_path, clonado, nome, codec):
    vozes.clonar("Ana", gravar(tmp_path / nome, tom(5, 48_000), codec, 48_000))
    assert len(clonado[0]) / TAXA_DA_GRAVACAO == pytest.approx(5, abs=0.05)


def test_menos_de_cinco_diz_quanto_tem(vozes, tmp_path):
    with pytest.raises(VozInvalida, match="tem 4,7 s de fala; preciso de pelo menos 5"):
        vozes.clonar("Ana", gravar(tmp_path / "a.wav", tom(4.7), "pcm_s16le"))


def test_pula_o_silencio_do_comeco(vozes, tmp_path, clonado):
    chiado = np.random.default_rng(0).normal(0, 1e-4, 32 * TAXA_DA_GRAVACAO).astype(np.float32)
    vozes.clonar("Ana", gravar(tmp_path / "a.wav", np.concatenate([chiado, tom(8)]), "pcm_s16le"))
    assert len(clonado[0]) / TAXA_DA_GRAVACAO == pytest.approx(8, abs=0.25)


def test_batida_no_microfone_nao_apaga_a_fala(vozes, tmp_path, clonado):
    batida = np.ones(int(0.3 * TAXA_DA_GRAVACAO), np.float32) * 0.99
    vozes.clonar("Ana", gravar(tmp_path / "a.wav", np.concatenate([tom(12) / 20, batida]), "pcm_s16le"))
    assert len(clonado[0]) / TAXA_DA_GRAVACAO == pytest.approx(12.3, abs=0.1)


def test_silencio_comprido(vozes, tmp_path, clonado):
    mudo = np.zeros(TAXA_DA_GRAVACAO * 90, np.float32)
    vozes.clonar("Ana", gravar(tmp_path / "a.wav", np.concatenate([mudo, tom(10)]), "pcm_s16le"))
    assert len(clonado[0]) / TAXA_DA_GRAVACAO == pytest.approx(10, abs=0.25)
    with pytest.raises(VozInvalida, match="0,[5-7] s de fala"):
        vozes.clonar("Bia", gravar(tmp_path / "b.wav", np.concatenate([tom(0.5), mudo]), "pcm_s16le"))
    with pytest.raises(VozInvalida, match="muda"):
        vozes.clonar("Bia", gravar(tmp_path / "c.wav", mudo, "pcm_s16le"))


def test_estereo_nao_estoura(vozes, tmp_path, clonado):
    vozes.clonar("Ana", gravar(tmp_path / "a.wav", tom(6) * 3, "pcm_s16le", canais="stereo"))
    assert np.abs(clonado[0]).max() <= 1


def test_duas_clonagens_com_o_mesmo_nome(vozes, tmp_path, monkeypatch):
    juntas = threading.Barrier(2)
    monkeypatch.setattr(modulo, "criar_clone", lambda _: (juntas.wait(5), np.zeros((510, 1, 256), np.float32))[1])
    audio, respostas = gravar(tmp_path / "a.wav", tom(6), "pcm_s16le"), []

    def clonar():
        try:
            respostas.append(vozes.clonar("Ana", audio)["id"])
        except VozInvalida as erro:
            respostas.append(str(erro))

    linhas = [threading.Thread(target=clonar) for _ in range(2)]
    [linha.start() for linha in linhas], [linha.join() for linha in linhas]
    assert sorted(respostas) == ["Ana", 'Já existe uma voz chamada "Ana".']


def test_arquivo_ruim_nao_esconde_as_outras_vozes(vozes):
    vozes.misturar("Ana", [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}])
    for nome in ("quebrada", "A+B", "Z*2"):
        (modulo.VOZES / f"{nome}.npy").touch()
    (modulo.VOZES / "T.npy").write_bytes((modulo.VOZES / "Ana.npy").read_bytes())
    (modulo.VOZES / "T.json").touch()
    assert len(vozes.lista()) == 56


@pytest.mark.parametrize(("nome", "fica"), [("हिंदी", "हिंदी"), ("Joa\u0303o", "João"), ("a_b*c+d/..", "abcd"), ("Zé\tII", "Zé II")])
def test_nome_com_acento_e_sinais(vozes, nome, fica):
    assert vozes.misturar(nome, [{"voz": "pf_dora", "peso": 1}, {"voz": "pm_alex", "peso": 1}])["nome"] == fica


def test_mp3_emendado_ou_estragado(tmp_path):
    um = gravar(tmp_path / "1.mp3", tom(6), "libmp3lame").read_bytes()
    outro = gravar(tmp_path / "2.mp3", tom(6, 48_000), "libmp3lame", 48_000, "stereo").read_bytes()
    (tmp_path / "emendado.mp3").write_bytes(um + outro)
    assert len(ler_audio(tmp_path / "emendado.mp3")) / TAXA_DA_GRAVACAO == pytest.approx(12, abs=0.3)
    (tmp_path / "ruim.mp3").write_bytes(um[:20_000] + b"\x55" * 3_000 + um[23_000:])
    assert len(ler_audio(tmp_path / "ruim.mp3")) / TAXA_DA_GRAVACAO > 5


def test_arquivo_que_nao_e_audio(vozes, tmp_path):
    (tmp_path / "a.mp3").write_bytes(b"isto nao e audio" * 100)
    with pytest.raises(VozInvalida, match="Não consegui ler"):
        vozes.clonar("Ana", tmp_path / "a.mp3")
