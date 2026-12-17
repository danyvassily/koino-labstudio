"""KOINO labstudio — OpenAI-compatible TTS server running on Colab VM (MIT Open Source)."""

import io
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

dtype = torch.float16 if torch.cuda.is_available() else torch.float32
device = "cuda:0" if torch.cuda.is_available() else "cpu"
tts_model = Qwen3TTSModel.from_pretrained(MODEL_ID, device_map=device, dtype=dtype)


class SpeechRequest(BaseModel):
    model: str = "koino-tts"
    input: str
    voice: str = "Vivian"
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
    wavs, sr = tts_model.generate_custom_voice(text=req.input, language="Auto", speaker=req.voice)
    buf = io.BytesIO()
    sf.write(buf, wavs[0], sr, format="WAV")
    return Response(content=buf.getvalue(), media_type="audio/wav")


if __name__ == "__main__":
    uvicorn.run(app, host="127.0.0.1", port=18081, log_level="warning")
