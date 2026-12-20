"""KOINO labstudio — OpenAI-compatible TTS server running on Colab VM (MIT Open Source)."""

import io
import threading
import numpy as np
import os
import secrets
from pathlib import Path
from fastapi import FastAPI, Header, HTTPException
from fastapi.responses import Response
from pydantic import BaseModel
import soundfile as sf
import torch
from qwen_tts import Qwen3TTSModel
import uvicorn

app = FastAPI(title="KOINO labstudio TTS")

MODEL_ID = os.environ.get("KOINO_TTS_MODEL", "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice")
KEY_FILE = Path(os.environ.get("KOINO_SESSION_KEY_FILE", "/content/koino-session.key"))
SESSION_KEY = KEY_FILE.read_text().strip() if KEY_FILE.exists() else ""

# FP16 sampling can overflow on Turing. Select the same stable path as the
# standalone voice service and validate the waveform before reporting ready.
dtype = torch.bfloat16 if torch.cuda.is_available() else torch.float32
lock = threading.Lock()
device = "cuda:0" if torch.cuda.is_available() else "cpu"
tts_model = Qwen3TTSModel.from_pretrained(MODEL_ID, device_map=device, dtype=dtype, attn_implementation="eager")

def speak(text, language, speaker):
    with lock, torch.inference_mode():
        wavs, sr = tts_model.generate_custom_voice(text=text, language=language, speaker=speaker)
        wav = np.asarray(wavs[0], dtype=np.float32)
        if sr <= 0 or not wav.size or not np.isfinite(wav).all():
            raise HTTPException(status_code=500, detail="Invalid audio")
        return wav, sr

speak("Bonjour.", "French", "Serena")


class SpeechRequest(BaseModel):
    model: str = "koino-tts"
    input: str
    voice: str = "Vivian"
    language: str = "Auto"
    response_format: str = "wav"


@app.get("/health")
def health():
    return {"status": "ok", "model": MODEL_ID, "device": device}


@app.post("/v1/audio/speech")
def create_speech(req: SpeechRequest, authorization: str | None = Header(default=None)):
    if SESSION_KEY:
        expected = f"Bearer {SESSION_KEY}"
        if not authorization or not secrets.compare_digest(authorization, expected):
            raise HTTPException(status_code=401, detail="Unauthorized")
    if not req.input.strip():
        raise HTTPException(status_code=400, detail="Empty input")
    wav, sr = speak(req.input, req.language, req.voice)
    buf = io.BytesIO()
    sf.write(buf, wav, sr, format="WAV")
    return Response(content=buf.getvalue(), media_type="audio/wav")


if __name__ == "__main__":
    uvicorn.run(app, host="127.0.0.1", port=18081, log_level="warning")
