"""voice-engine tests with the model libraries faked (no torch, whisper or pocket-tts here)."""
import hashlib
import logging
import threading

import numpy as np
import pytest
from fastapi.testclient import TestClient

import app as ve

CANARY = "ZEBRA-CANARY-4410 copper kettle"


@pytest.fixture()
def client(monkeypatch):
    calls = {"stream": []}
    monkeypatch.setattr(ve, "models", ve.Models())
    monkeypatch.setattr(ve.models, "transcribe", lambda pcm: ("hello there", "en"))

    def stream(text, voice, stop):
        calls["stream"].append((len(text), voice))
        for _ in range(4):  # 4 chunks of 500 samples
            if stop.is_set():
                return
            yield np.full(500, 100, dtype=np.int16)

    monkeypatch.setattr(ve.models, "stream", stream)
    with TestClient(ve.app) as c:
        c.calls = calls
        yield c


def test_health_reports_no_watermark_no_cloning_and_lazy_models(client):
    body = client.get("/health").json()
    assert body["tts"]["model"] == "pocket-tts" and body["tts"]["watermark"] is False
    assert body["tts"]["cloning"] is False
    assert body["stt"]["loaded"] is False and body["tts"]["loaded"] is False
    assert body["stt"]["ready"] is False
    assert body["version"] == ve.VERSION


def test_stt(client):
    r = client.post("/stt", content=b"\x01\x00" * 16000, headers={"content-type": "application/octet-stream"})
    assert r.status_code == 200
    assert r.json() == {"text": "hello there", "language": "en", "duration_ms": 1000, "proc_ms": r.json()["proc_ms"]}
    assert client.post("/stt", content=b"\x01").status_code == 422
    assert client.post("/stt", content=b"").status_code == 422
    assert client.post("/stt", content=b"\0" * (ve.MAX_STT_BYTES + 2)).status_code == 413


def test_tts_streams_pcm_in_the_preset_voice(client):
    r = client.post("/tts", json={"text": "Hello.", "preset": "Warm"})
    assert r.status_code == 200
    assert r.headers["x-sample-rate"] == "24000"
    assert r.headers["content-type"] == "application/octet-stream"
    assert len(r.content) == 4000
    assert client.calls["stream"][-1] == (6, ve.PRESETS["Warm"])
    client.post("/tts", json={"text": "Hello."})
    assert client.calls["stream"][-1] == (6, ve.DEFAULT_VOICE), "no preset -> default voice"
    client.post("/tts", json={"text": "Hello.", "preset": "Nonexistent"})
    assert client.calls["stream"][-1] == (6, ve.DEFAULT_VOICE)


def test_cloned_voice_falls_back_to_default(client):
    sha = hashlib.sha256(b"old-chatterbox-conds").hexdigest()
    r = client.post("/tts", json={"text": "hi", "voice": {"sha256": sha, "conditioning_b64": "AAAA"}, "preset": None})
    assert r.status_code == 200 and r.headers["x-voice-fallback"] == "cloning-disabled"
    assert client.calls["stream"][-1][1] == ve.DEFAULT_VOICE


def test_cloning_endpoint_is_disabled(client):
    r = client.post("/voices/condition", content=b"clip")
    assert r.status_code == 501 and r.json() == {"error": "cloning_disabled"}
    assert client.post("/voices/condition", content=b"\0" * (ve.MAX_CLIP_BYTES + 1)).status_code == 413


def test_tts_validation_never_echoes_input(client):
    r = client.post("/tts", json={"text": CANARY * 20})
    assert r.status_code == 422
    assert CANARY not in r.text
    assert client.post("/tts", json={"text": "x", "exaggeration": 5}).status_code == 422
    assert client.post("/tts", content=b"\0" * (ve.MAX_TTS_BODY + 1)).status_code == 413


def test_engine_error_before_audio_is_a_clean_500_and_logs_type_only(client, caplog, monkeypatch):
    caplog.set_level(logging.DEBUG)
    client.post("/tts", json={"text": CANARY})
    client.post("/stt", content=CANARY.encode() + b"\0")

    def failing(text, voice, stop):
        raise RuntimeError(CANARY)
        yield  # pragma: no cover

    monkeypatch.setattr(ve.models, "stream", failing)
    with TestClient(ve.app, raise_server_exceptions=False) as c:
        r = c.post("/tts", json={"text": CANARY})
    assert r.status_code == 500 and CANARY not in r.text
    assert CANARY not in caplog.text
    assert "RuntimeError" in caplog.text  # the error type is logged, never its message
    assert logging.getLogger("uvicorn.access").disabled


def test_producer_stops_when_asked():
    import queue

    m = ve.Models()
    stop = threading.Event()

    def stream(text, voice, stop_ev):
        for i in range(100):
            if i == 2:
                stop.set()  # the client hung up after two chunks
            yield np.full(10, 1, dtype=np.int16)

    m.stream = stream
    q = queue.Queue()
    orig = ve.models
    ve.models = m
    try:
        ve._produce("x", "alba", stop, q)
    finally:
        ve.models = orig
    items = []
    while not q.empty():
        items.append(q.get())
    assert items[-1] is None and len(items) <= 4


def test_warm_up_loads_every_preset_voice_and_marks_ready(client, monkeypatch):
    def load_stt():
        ve.models.stt = "STT"
        return "STT"

    def load_tts():
        ve.models.tts = "TTS"
        return "TTS"

    loaded = []
    monkeypatch.setattr(ve.models, "_device", lambda: "cpu")
    monkeypatch.setattr(ve.models, "_stt", load_stt)
    monkeypatch.setattr(ve.models, "_tts", load_tts)
    monkeypatch.setattr(ve.models, "_warm_stt", lambda: None)
    monkeypatch.setattr(ve.models, "_voice_state", lambda v: loaded.append(v))
    assert client.get("/health").json()["state"] == "idle"
    ve.models.warm()
    body = client.get("/health").json()
    assert body["state"] == "ready" and body["error"] is None
    assert body["stt"]["ready"] is True and body["tts"]["ready"] is True
    assert set(loaded) == {ve.DEFAULT_VOICE, *ve.PRESETS.values()}


def test_warm_up_failure_reports_type_name_only(client, monkeypatch):
    def boom():
        raise RuntimeError(CANARY)

    monkeypatch.setattr(ve.models, "_device", lambda: "cpu")
    monkeypatch.setattr(ve.models, "_stt", boom)
    ve.models.warm()
    body = client.get("/health").json()
    assert body["state"] == "error" and body["error"] == "RuntimeError"
    assert CANARY not in str(body)
    assert body["stt"]["ready"] is False


def test_render_cache_only_for_flagged_requests(client, monkeypatch, tmp_path):
    monkeypatch.setattr(ve, "RENDER_DIR", tmp_path)
    r = client.post("/tts", json={"text": CANARY})  # a reply: never cached
    assert r.status_code == 200 and "x-render-cache" not in r.headers
    assert not any(tmp_path.rglob("*.pcm"))
    r1 = client.post("/tts", json={"text": "I will not remember this.", "preset": "Warm", "cache": True})
    assert r1.headers["x-render-cache"] == "miss" and len(r1.content) == 4000
    files = list(tmp_path.rglob("*.pcm"))
    assert len(files) == 1 and CANARY.encode() not in files[0].read_bytes()
    r2 = client.post("/tts", json={"text": "I will not remember this.", "preset": "Warm", "cache": True})
    assert r2.headers["x-render-cache"] == "hit" and r2.content == r1.content
    r3 = client.post("/tts", json={"text": "I will not remember this.", "preset": "Hushed", "cache": True})
    assert r3.headers["x-render-cache"] == "miss", "each voice has its own render"


def test_presets_can_be_overridden(monkeypatch):
    monkeypatch.setenv("VOICE_PRESETS", "Warm=marius, Hushed = eve ,junk")
    p = ve._presets()
    assert p["Warm"] == "marius" and p["Hushed"] == "eve" and p["Bright"] == ve.DEFAULT_PRESETS["Bright"]


def test_stt_falls_back_to_cpu_when_mps_fails(monkeypatch):
    m = ve.Models()
    monkeypatch.setattr(m, "_stt_target", lambda: "mps")
    made = []

    def make(dev):
        made.append(dev)
        if dev == "mps":
            raise RuntimeError("MPS device not available")
        return "CPU-STT"

    monkeypatch.setattr(m, "_make_stt", make)
    assert m._stt() == "CPU-STT" and m.stt_device == "cpu" and made == ["mps", "cpu"]
