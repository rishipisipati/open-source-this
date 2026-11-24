# syntax=docker/dockerfile:1
# Church of Zero Memory voice-engine: FastAPI sidecar hosting faster-whisper (STT) and Chatterbox
# (TTS + voice conditioning). Internal network only; no published port, no auth (see ADR section 3).
# CPU by default. NVIDIA GPU:  docker compose build --build-arg TORCH_INDEX=https://download.pytorch.org/whl/cu124 voice-engine
# (and enable the GPU block in docker-compose.yml). Models download on first use into /models (a volume).
ARG PYTHON_VERSION=3.11
FROM python:${PYTHON_VERSION}-slim
ARG TORCH_INDEX=https://download.pytorch.org/whl/cpu
ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1 \
    PIP_DISABLE_PIP_VERSION_CHECK=1 \
    HF_HOME=/models/hf \
    XDG_CACHE_HOME=/models/cache \
    NUMBA_CACHE_DIR=/models/numba \
    HF_HUB_DISABLE_TELEMETRY=1 \
    GRADIO_ANALYTICS_ENABLED=False \
    VOICE_PORT=8000
RUN apt-get update \
 && apt-get install -y --no-install-recommends libsndfile1 \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY requirements.txt ./
# torch/torchaudio resolve from TORCH_INDEX (local version 2.6.0+cpu / +cu124 wins over PyPI's).
RUN pip install --extra-index-url "${TORCH_INDEX}" -r requirements.txt
# The container filesystem is read-only at runtime, so Python could never cache bytecode and would
# recompile torch/transformers on every start (slow imports that also stall /health). Compile once here.
RUN python -m compileall -q -j 0 "$(python -c 'import sysconfig; print(sysconfig.get_paths()["purelib"])')" > /dev/null || true
COPY app.py ./
# Debian already has a system group named "voice" (audio devices), so the service user is "zmvoice".
RUN groupadd --gid 10001 zmvoice \
 && useradd --uid 10001 --gid zmvoice --no-create-home --shell /usr/sbin/nologin zmvoice \
 && mkdir -p /models && chown zmvoice:zmvoice /models
USER zmvoice
EXPOSE 8000
HEALTHCHECK --interval=15s --timeout=3s --start-period=30s --retries=5 \
  CMD ["python", "-c", "import sys,urllib.request; sys.exit(0 if urllib.request.urlopen('http://127.0.0.1:8000/health', timeout=2).status == 200 else 1)"]
CMD ["python", "app.py"]
