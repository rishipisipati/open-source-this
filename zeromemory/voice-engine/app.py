"""Church of Zero Memory voice engine: a stateless model host for the API (internal network only).

POST /stt (PCM16 16 kHz -> text, faster-whisper), POST /tts (text -> PCM16 24 kHz streamed as it is
generated, Kyutai Pocket TTS on CPU), GET /health. Voice cloning is turned off in this version
(POST /voices/condition answers 501). No domain logic. Nothing is logged except startup events,
numbers (durations) and error type names; no request content is ever logged. Disk use: the model
cache, plus a render cache holding ONLY audio the API explicitly flags `cache: true` (the fixed
preview phrase and persona greetings, which are configuration, never conversation). Models
download, load and warm up at startup, including every preset voice.
"""
import os

# Quiet third-party progress bars/warnings before they are imported: the console shows our own
# short status lines only.
os.environ.setdefault("TQDM_DISABLE", "1")
os.environ.setdefault("TRANSFORMERS_VERBOSITY", "error")

import asyncio
import hashlib
import importlib.util
import io
import logging
import queue
import threading
import time
import warnings
from pathlib import Path

from fastapi import FastAPI, Request
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse, StreamingResponse
from pydantic import BaseModel, Field, ValidationError

VERSION = "0.3.0"
IN_RATE, OUT_RATE = 16_000, 24_000
MAX_STT_BYTES = 960_000  # 30 s of PCM16 at 16 kHz
MAX_CLIP_BYTES = 10 * 1024 * 1024
MAX_TTS_BODY = 3_000_000
CHUNK_SAMPLES = 960  # 40 ms
STT_MODEL = os.environ.get("VOICE_STT_MODEL", "small")
TTS_MODEL_ID = "pocket-tts"
WARM_TEXT = "Ready when you are."
# The API's built-in voices -> Pocket TTS catalog voices. Override: VOICE_PRESETS="Warm=marius,Hushed=eve".
DEFAULT_PRESETS = {"Hushed": "fantine", "Warm": "jean", "Bright": "cosette", "Fervent": "javert"}
DEFAULT_VOICE = os.environ.get("VOICE_DEFAULT_VOICE", "alba")


def _presets() -> dict[str, str]:
    out = dict(DEFAULT_PRESETS)
    for pair in os.environ.get("VOICE_PRESETS", "").split(","):
        name, _, voice = pair.partition("=")
        if name.strip() and voice.strip():
            out[name.strip()] = voice.strip()
    return out


PRESETS = _presets()


def _render_dir() -> Path:
    if os.environ.get("VOICE_RENDER_CACHE"):
        return Path(os.environ["VOICE_RENDER_CACHE"])
    if os.environ.get("HF_HOME"):  # container: /models/hf -> /models/renders (same volume)
        return Path(os.environ["HF_HOME"]).parent / "renders"
    return Path.home() / ".cache" / "zeromemory" / "renders"


RENDER_DIR = _render_dir()
warnings.filterwarnings("ignore", category=FutureWarning)
warnings.filterwarnings("ignore", category=UserWarning)
# Load everything in a background thread at startup (the first start downloads the models), so the
# first call does not stall on a download. "false" = load lazily on first use instead.
PRELOAD = os.environ.get("VOICE_PRELOAD", "true").strip().lower() != "false"

log = logging.getLogger("voice_engine")
logging.getLogger("uvicorn.access").disabled = True


def pick_device() -> str:
    """Device for Whisper. Pocket TTS always runs on CPU (that is what it is built for)."""
    want = os.environ.get("VOICE_DEVICE", "auto")
    if want != "auto":
        return want
    try:
        import torch

        if torch.cuda.is_available():
            return "cuda"
    except ImportError:
        pass
    return "cpu"


class Models:
    """Model holders. Tests replace transcribe/stream/synthesize with fakes."""

    def __init__(self) -> None:
        self.device: str | None = None
        self.stt = None
        self.tts = None
        self.voice_states: dict[str, object] = {}
        self.stt_sem = asyncio.Semaphore(1)
        self.load_lock = threading.Lock()
        self.tts_lock = threading.Lock()  # Pocket TTS generation is not thread-safe
        self.stt_device: str | None = None
        self.state = "idle"  # idle | loading | ready | error (warm-up progress, for /health)
        self.error: str | None = None  # exception type name only, never a message

    def warm(self) -> None:
        """Download (first start) and load Whisper, Pocket TTS and every preset voice, then run one
        throwaway synthesis. Runs in a daemon thread."""
        self.state = "loading"
        log.warning("warming up: loading models (the first start downloads them)")
        try:
            self._device()
            self._stt()
            self._warm_stt()
            self._tts()
            for voice in sorted({DEFAULT_VOICE, *PRESETS.values()}):
                self._voice_state(voice)
            t0 = time.monotonic()
            warm = self.synthesize(WARM_TEXT, DEFAULT_VOICE)
            warm.fill(0)
            log.warning("tts warm-up synthesis took %d ms", int((time.monotonic() - t0) * 1000))
        except Exception as exc:  # noqa: BLE001 - report the type only
            self.state, self.error = "error", type(exc).__name__
            log.warning("warm-up failed: %s", type(exc).__name__)
            return
        self.state = "ready"
        log.warning("warm-up done (stt on %s, tts on cpu, %d voices)", self.stt_device, len(self.voice_states))

    def _device(self) -> str:
        if self.device is None:
            self.device = pick_device()
        return self.device

    def transcribe(self, pcm: bytes) -> tuple[str, str]:
        import numpy as np

        model = self._stt()
        audio = np.frombuffer(pcm, dtype=np.int16).astype(np.float32) / 32768.0
        try:
            segments, info = model.transcribe(audio, beam_size=1, vad_filter=False)
            return "".join(s.text for s in segments).strip(), info.language
        finally:
            audio.fill(0.0)

    @staticmethod
    def _make_stt(dev: str):
        from faster_whisper import WhisperModel

        # CTranslate2's Metal (MPS) backend is experimental and has no INT8 GEMM: float16 there.
        compute = {"cuda": "float16", "mps": "float16"}.get(dev, "int8")
        return WhisperModel(STT_MODEL, device=dev, compute_type=compute)

    def _stt_target(self) -> str:
        want = os.environ.get("VOICE_STT_DEVICE", "auto").strip().lower()
        if want in ("cpu", "cuda", "mps"):
            return want
        # MPS for Whisper is opt-in too (VOICE_STT_DEVICE=mps): CTranslate2's Metal backend is
        # experimental and was slower than CPU int8 for short utterances.
        return "cuda" if self._device() == "cuda" else "cpu"

    def _stt(self):
        with self.load_lock:  # warm-up thread and a request must not load twice
            if self.stt is None:
                dev = self._stt_target()
                try:
                    self.stt = self._make_stt(dev)
                except Exception as exc:  # noqa: BLE001 - e.g. a CTranslate2 build without MPS
                    if dev == "cpu":
                        raise
                    log.warning("stt on %s failed (%s); using cpu", dev, type(exc).__name__)
                    dev = "cpu"
                    self.stt = self._make_stt(dev)
                self.stt_device = dev
                log.warning("stt model loaded on %s", dev)
            return self.stt

    def _warm_stt(self) -> None:
        """Run half a second of silence through Whisper: compiles kernels and proves the device
        works. The MPS backend is experimental, so if it fails here, fall back to CPU."""
        import numpy as np

        silence = np.zeros(IN_RATE // 2, dtype=np.float32)
        try:
            segments, _ = self.stt.transcribe(silence, beam_size=1, vad_filter=False)
            list(segments)
        except Exception as exc:  # noqa: BLE001
            if self.stt_device == "cpu":
                raise
            log.warning("stt on %s failed at warm-up (%s); using cpu", self.stt_device, type(exc).__name__)
            with self.load_lock:
                self.stt = self._make_stt("cpu")
                self.stt_device = "cpu"

    def _tts(self):
        with self.load_lock:
            if self.tts is None:
                from pocket_tts import TTSModel

                self.tts = TTSModel.load_model()
                log.warning("tts model loaded (pocket-tts)")
            return self.tts

    def _voice_state(self, voice: str):
        model = self._tts()
        with self.load_lock:
            if voice not in self.voice_states:
                self.voice_states[voice] = model.get_state_for_audio_prompt(voice)
            return self.voice_states[voice]

    def voice_for(self, preset: str | None) -> str:
        return PRESETS.get(preset or "", DEFAULT_VOICE)

    def stream(self, text: str, voice: str, stop: threading.Event):
        """Yield int16 numpy chunks at 24 kHz as Pocket TTS produces them (first chunk ~0.2 s)."""
        import numpy as np

        model = self._tts()
        state = self._voice_state(voice)
        with self.tts_lock:
            for chunk in model.generate_audio_stream(state, text, stop=stop):
                out = (chunk.clamp(-1, 1).cpu().numpy() * 32767).astype(np.int16)
                chunk.zero_()
                yield out

    def synthesize(self, text: str, voice: str):
        """The whole utterance as one int16 numpy array (warm-up and cached renders)."""
        import numpy as np

        parts = list(self.stream(text, voice, threading.Event()))
        out = np.concatenate(parts) if parts else np.zeros(0, dtype=np.int16)
        for p in parts:
            p.fill(0)
        return out


def render_key(text: str, voice: str) -> str:
    return hashlib.sha256(f"{VERSION}|{TTS_MODEL_ID}|{voice}|{text}".encode()).hexdigest()


def render_read(key: str) -> bytes | None:
    try:
        return (RENDER_DIR / key[:2] / f"{key}.pcm").read_bytes()
    except OSError:
        return None


def render_write(key: str, pcm: bytes) -> None:
    try:
        d = RENDER_DIR / key[:2]
        d.mkdir(parents=True, exist_ok=True)
        tmp = d / f".{key}.tmp"
        tmp.write_bytes(pcm)
        tmp.replace(d / f"{key}.pcm")
    except OSError as exc:  # a read-only or full disk only costs the cache
        log.warning("render cache write failed: %s", type(exc).__name__)


models = Models()
app = FastAPI(title="voice-engine", docs_url=None, redoc_url=None, openapi_url=None)


def err(status: int, code: str) -> JSONResponse:
    return JSONResponse({"error": code}, status_code=status)


@app.exception_handler(RequestValidationError)
async def _invalid(_req: Request, _exc: RequestValidationError) -> JSONResponse:
    return err(422, "invalid_request")  # never echo the input back


@app.exception_handler(Exception)
async def _internal(_req: Request, exc: Exception) -> JSONResponse:
    log.error("request failed: %s", type(exc).__name__)  # type only, never the message
    return err(500, "internal")


async def read_limited(request: Request, limit: int) -> bytes | None:
    buf = bytearray()
    async for chunk in request.stream():
        buf += chunk
        if len(buf) > limit:
            buf[:] = b"\0" * len(buf)
            return None
    return bytes(buf)


@app.get("/health")
async def health() -> dict:
    # Never import torch or touch a model here: /health must answer instantly even while the
    # warm-up thread is downloading or loading.
    dev = models.device or "pending"
    stt_loaded, tts_loaded = models.stt is not None, models.tts is not None
    if PRELOAD:  # ready = loaded AND warmed up, so the API refuses calls until they will be fast
        stt_ok = tts_ok = models.state == "ready"
    else:  # lazy mode: ready = the library is installed (the first call pays the load)
        stt_ok = stt_loaded or importlib.util.find_spec("faster_whisper") is not None
        tts_ok = tts_loaded or importlib.util.find_spec("pocket_tts") is not None
    return {
        "state": models.state,
        "error": models.error,
        "stt": {"ready": stt_ok, "loaded": stt_loaded, "model": STT_MODEL, "device": models.stt_device or dev},
        "tts": {"ready": tts_ok, "loaded": tts_loaded, "model": TTS_MODEL_ID, "device": "cpu", "watermark": False,
                "cloning": False},
        "version": VERSION,
    }


@app.post("/stt")
async def stt(request: Request):
    pcm = await read_limited(request, MAX_STT_BYTES)
    if pcm is None:
        return err(413, "too_large")
    if not pcm or len(pcm) % 2:
        return err(422, "bad_pcm")
    t0 = time.monotonic()
    async with models.stt_sem:
        text, lang = await asyncio.to_thread(models.transcribe, pcm)
    audio_ms, proc_ms = len(pcm) // 2 * 1000 // IN_RATE, int((time.monotonic() - t0) * 1000)
    log.warning("stt %d ms of audio in %d ms on %s", audio_ms, proc_ms, models.stt_device)  # numbers only
    return {"text": text, "language": lang, "duration_ms": audio_ms, "proc_ms": proc_ms}


class VoiceRef(BaseModel):
    sha256: str = Field(pattern=r"^[0-9a-f]{64}$")
    conditioning_b64: str | None = None


class TtsReq(BaseModel):
    text: str = Field(min_length=1, max_length=400)
    # Accepted for compatibility; Pocket TTS has no exaggeration / CFG knobs.
    exaggeration: float = Field(0.5, ge=0.25, le=2.0)
    cfg_weight: float = Field(0.5, ge=0.0, le=1.0)
    voice: VoiceRef | None = None
    # Name of the API's built-in voice (Hushed, Warm, ...): picks the Pocket TTS catalog voice.
    preset: str | None = Field(None, max_length=60)
    # Only the API's fixed preview phrase and persona greetings set this; replies never do.
    cache: bool = False


def _stream_bytes(pcm: bytes, headers: dict) -> StreamingResponse:
    step = CHUNK_SAMPLES * 2
    return StreamingResponse((pcm[i:i + step] for i in range(0, len(pcm), step)),
                             media_type="application/octet-stream", headers=headers)


def _produce(text: str, voice: str, stop: threading.Event, q: "queue.Queue") -> None:
    """Worker thread: runs one generation to completion (or until `stop`), always ends the queue."""
    try:
        for chunk in models.stream(text, voice, stop):
            if stop.is_set():
                chunk.fill(0)
                break
            q.put(chunk)
        q.put(None)
    except Exception as exc:  # noqa: BLE001 - handed to the request; type only is logged
        q.put(exc)


@app.post("/tts")
async def tts(request: Request):
    body = await read_limited(request, MAX_TTS_BODY)
    if body is None:
        return err(413, "too_large")
    try:
        req = TtsReq.model_validate_json(body)
    except ValidationError:
        return err(422, "invalid_request")
    headers = {"X-Sample-Rate": str(OUT_RATE)}
    voice = models.voice_for(req.preset)
    if req.voice is not None:  # a cloned voice: cloning is off in this version
        headers["X-Voice-Fallback"] = "cloning-disabled"
    t0 = time.monotonic()
    if req.cache:
        key = render_key(req.text, voice)
        hit = await asyncio.to_thread(render_read, key)
        if hit:
            headers["X-Render-Cache"] = "hit"
            return _stream_bytes(hit, headers)
        samples = await asyncio.to_thread(models.synthesize, req.text, voice)
        pcm = samples.tobytes()
        samples.fill(0)
        await asyncio.to_thread(render_write, key, pcm)
        headers["X-Render-Cache"] = "miss"
        return _stream_bytes(pcm, headers)

    # Live: stream chunks as Pocket TTS produces them. The first chunk is awaited here so an
    # engine error still becomes a clean 500 before any audio is sent.
    stop, q = threading.Event(), queue.Queue()
    threading.Thread(target=_produce, args=(req.text, voice, stop, q), daemon=True).start()
    first = await asyncio.to_thread(q.get)
    if isinstance(first, Exception):
        raise first
    first_ms = int((time.monotonic() - t0) * 1000)
    chars = len(req.text)

    async def body_iter():
        item, samples = first, 0
        try:
            while item is not None:
                samples += len(item)
                data = item.tobytes()
                item.fill(0)
                yield data
                item = await asyncio.to_thread(q.get)
                if isinstance(item, Exception):
                    log.warning("tts stream failed: %s", type(item).__name__)
                    break
        finally:
            stop.set()  # the client hung up (barge-in) or we are done: stop generating
            log.warning("tts %d chars -> %d ms of audio; first audio in %d ms, total %d ms",
                        chars, samples * 1000 // OUT_RATE, first_ms, int((time.monotonic() - t0) * 1000))

    if first is None:
        return _stream_bytes(b"", headers)
    return StreamingResponse(body_iter(), media_type="application/octet-stream", headers=headers)


@app.post("/voices/condition")
async def condition(request: Request):
    # Voice cloning is turned off in this version: drain and zero the upload, then say so.
    clip = await read_limited(request, MAX_CLIP_BYTES)
    if clip is None:
        return err(413, "too_large")
    return err(501, "cloning_disabled")


if __name__ == "__main__":
    import uvicorn

    logging.basicConfig(level=logging.WARNING)
    if PRELOAD:
        threading.Thread(target=models.warm, name="warm-up", daemon=True).start()
    uvicorn.run(app, host=os.environ.get("VOICE_HOST", "0.0.0.0"), port=int(os.environ.get("VOICE_PORT", "8000")),
                access_log=False, log_level="warning", server_header=False)
