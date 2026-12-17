"""KOINO labstudio — Autonomous Colab VM runtime bootstrap (MIT Open Source).

Executed inside the user's Google Colab VM over `colab exec`. Automatically detects
available NVIDIA GPU/CUDA (or falls back to CPU), fetches verified llama.cpp binaries,
downloads the user's selected Hugging Face GGUF model (public or gated via HF_TOKEN),
and starts an OpenAI-compatible inference server (and optional TTS server) bound to
127.0.0.1 on the Colab VM for secure SSH tunnel forwarding.
"""

import hashlib
import json
import os
import shutil
import signal
import subprocess as sp
import sys
import tarfile
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

os.umask(0o077)
BASE_DIR = Path(os.environ.get("KOINO_BASE_DIR", "/content/koino-labstudio"))
MODELS_DIR = BASE_DIR / "models"

LLAMA_RELEASE_TAG = "b13304"
CUDA_ASSETS = {
    "llama": "4608f69e25a100abf69f96a44d44cbf5adb0fc35ff8af2608d1a48ca75211772",
    "cudart-llama": "31cce14f8f3aa2f7dc7132718cb456acb3845d3e9771482847c13b0c452c5590",
}

MODEL_REPO = os.environ.get("KOINO_MODEL_REPO", "unsloth/Qwen3-14B-GGUF").strip()
MODEL_FILE = os.environ.get("KOINO_MODEL_FILE", "Qwen3-14B-IQ4_XS.gguf").strip()
MODEL_ALIAS = os.environ.get("KOINO_MODEL_ALIAS", "koino-llm").strip() or "koino-llm"
CTX_SIZE = max(2048, int(os.environ.get("KOINO_CTX_SIZE", "32768")))
ENABLE_TTS = os.environ.get("KOINO_ENABLE_TTS", "0") == "1"
TTS_MODEL = os.environ.get("KOINO_TTS_MODEL", "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice").strip()
SESSION_KEY_FILE = Path(os.environ.get("KOINO_SESSION_KEY_FILE", "/content/koino-session.key"))


def probe_gpu():
    try:
        row = sp.check_output(
            [
                "nvidia-smi",
                "--query-gpu=name,memory.total,memory.free,driver_version",
                "--format=csv,noheader,nounits",
            ],
            text=True,
        ).splitlines()[0]
        print("KOINO_GPU_INFO:", row, flush=True)
        parts = [x.strip() for x in row.split(",")]
        return int(parts[1]), int(parts[2]), True
    except Exception:
        print("KOINO_GPU_INFO: CPU-only runtime", flush=True)
        return 0, 0, False


def _request_with_optional_hf_auth(url: str):
    req = urllib.request.Request(url, headers={"User-Agent": "koino-labstudio/1.0"})
    hf_tok = os.environ.get("HF_TOKEN", "").strip()
    if hf_tok and "huggingface.co" in url:
        req.add_header("Authorization", f"Bearer {hf_tok}")
    return req


def download_verified(url: str, dest: Path, expected_sha256: str | None = None) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    for attempt in range(3):
        try:
            if not dest.exists():
                part = dest.with_suffix(dest.suffix + ".partial")
                with urllib.request.urlopen(_request_with_optional_hf_auth(url), timeout=180) as r, part.open("wb") as f:
                    shutil.copyfileobj(r, f, 4 * 1024 * 1024)
                part.replace(dest)
            if expected_sha256:
                with dest.open("rb") as f:
                    actual = hashlib.file_digest(f, "sha256").hexdigest()
                if actual.lower() != expected_sha256.lower():
                    dest.unlink(missing_ok=True)
                    raise ValueError(f"SHA-256 mismatch for {dest.name}")
            return dest
        except Exception as exc:
            if attempt == 2:
                raise
            print(f"Retry download {dest.name}: {type(exc).__name__}", flush=True)
            time.sleep(3)
    return dest


def ensure_llama_server(has_gpu: bool):
    root = BASE_DIR / "bin"
    root.mkdir(exist_ok=True)
    marker = BASE_DIR / ("server-path-gpu" if has_gpu else "server-path-cpu")
    if not marker.exists():
        shutil.rmtree(root, ignore_errors=True)
        root.mkdir(exist_ok=True)
        if has_gpu:
            for name, checksum in CUDA_ASSETS.items():
                fname = f"{name}-{LLAMA_RELEASE_TAG}-bin-ubuntu-cuda-12.8-x64.tar.gz"
                url = f"https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_RELEASE_TAG}/{fname}"
                archive = download_verified(url, BASE_DIR / fname, checksum)
                with tarfile.open(archive) as tf:
                    tf.extractall(root, filter="data")
        else:
            fname = f"llama-{LLAMA_RELEASE_TAG}-bin-ubuntu-x64.tar.gz"
            url = f"https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_RELEASE_TAG}/{fname}"
            archive = download_verified(url, BASE_DIR / fname, None)
            with tarfile.open(archive) as tf:
                tf.extractall(root, filter="data")
        exe = next(root.rglob("llama-server"))
        exe.chmod(0o755)
        marker.write_text(str(exe))
    exe = Path(marker.read_text().strip())
    libs = {str(p.parent) for p in root.rglob("*.so*")} | {str(exe.parent)}
    env = {**os.environ, "LD_LIBRARY_PATH": ":".join(sorted(libs)) + ":" + os.environ.get("LD_LIBRARY_PATH", "")}
    sp.run([str(exe), "--version"], env=env, check=True)
    return exe, env


def resolve_hf_file(repo: str, filename: str):
    if repo.startswith("http://") or repo.startswith("https://"):
        return repo, Path(repo.split("?")[0]).name or "model.gguf", None, None
    api_url = f"https://huggingface.co/api/models/{repo}?blobs=true"
    with urllib.request.urlopen(_request_with_optional_hf_auth(api_url), timeout=30) as f:
        meta = json.load(f)
    siblings = meta.get("siblings", [])
    match = next((s for s in siblings if s.get("rfilename") == filename), None)
    if match is None and filename.lower() == "auto":
        ggufs = [s for s in siblings if s.get("rfilename", "").lower().endswith(".gguf")]
        if not ggufs:
            raise RuntimeError(
                f"No .gguf file found in '{repo}' (llama-server requires GGUF weights). "
                f"Search Hugging Face for '{repo.split('/')[-1]}-GGUF' or choose a GGUF quantization."
            )
        ggufs.sort(
            key=lambda s: (
                0 if "q4" in s["rfilename"].lower() or "iq4" in s["rfilename"].lower() else 1,
                int(s.get("size") or (s.get("lfs") or {}).get("size") or 0),
            )
        )
        match = ggufs[0]
        filename = match["rfilename"]
    if match is None:
        raise RuntimeError(f"File '{filename}' not found in Hugging Face repo '{repo}'")
    rev = meta.get("sha") or "main"
    size = match.get("size") or (match.get("lfs") or {}).get("size") or 0
    sha = (match.get("lfs") or {}).get("sha256")
    url = f"https://huggingface.co/{repo}/resolve/{rev}/{filename}"
    return url, filename, int(size), sha


def prepare_tts():
    py = sys.executable
    check_imports = "import torch, qwen_tts, soundfile, fastapi, uvicorn"
    if sp.run([py, "-c", check_imports], capture_output=True).returncode != 0:
        print("KOINO_INSTALL_TTS: Installing Qwen3-TTS packages inside Colab Python...", flush=True)
        if shutil.which("sox") is None:
            sp.run(["apt-get", "-qq", "update"], capture_output=True)
            sp.run(["apt-get", "-qq", "install", "-y", "sox"], capture_output=True)
        pip = sp.run(
            [py, "-m", "pip", "install", "-q", "qwen-tts", "soundfile", "fastapi", "uvicorn"],
            capture_output=True,
            text=True,
        )
        if pip.returncode != 0:
            print((pip.stderr or pip.stdout)[-1500:], flush=True)
            pip.check_returncode()
    sp.run(
        [py, "-c", f"from huggingface_hub import snapshot_download; print('KOINO_TTS_READY', snapshot_download({TTS_MODEL!r}))"],
        check=True,
    )


def _halt_pidfile(name: str, marker: str):
    p = BASE_DIR / name
    if p.exists():
        try:
            pid = int(p.read_text().strip())
            cmd = Path("/proc") / str(pid) / "cmdline"
            if cmd.exists() and marker.encode() in cmd.read_bytes():
                os.kill(pid, signal.SIGTERM)
                for _ in range(40):
                    if not cmd.exists() or not cmd.read_bytes():
                        break
                    time.sleep(0.25)
                else:
                    os.kill(pid, signal.SIGKILL)
        except Exception:
            pass
        p.unlink(missing_ok=True)


def start_servers():
    BASE_DIR.mkdir(parents=True, mode=0o700, exist_ok=True)
    MODELS_DIR.mkdir(parents=True, mode=0o700, exist_ok=True)
    total_vram, _, has_gpu = probe_gpu()
    url, resolved_name, size, sha = resolve_hf_file(MODEL_REPO, MODEL_FILE)
    safe_sub = MODEL_REPO.replace("/", "__") if "/" in MODEL_REPO else "direct"
    dest = MODELS_DIR / safe_sub / Path(resolved_name).name
    if size and not dest.exists() and shutil.disk_usage(BASE_DIR).free < size + 4 * 10**9:
        raise RuntimeError("Insufficient Colab VM disk space for model weights")

    print(f"KOINO_MODEL_TARGET: {MODEL_REPO} / {resolved_name} ({round(size / 1e9, 2)} GB)", flush=True)

    with ThreadPoolExecutor(3 if ENABLE_TTS else 2) as pool:
        fut_bin = pool.submit(ensure_llama_server, has_gpu)
        fut_model = pool.submit(download_verified, url, dest, sha)
        fut_tts = pool.submit(prepare_tts) if ENABLE_TTS else None
        exe, env = fut_bin.result()
        model_path = fut_model.result()
        if fut_tts is not None:
            fut_tts.result()

    (BASE_DIR / "model-path").write_text(str(model_path))

    _halt_pidfile("llm.pid", "llama-server")
    if SESSION_KEY_FILE.exists():
        SESSION_KEY_FILE.chmod(0o600)

    params = [
        str(exe),
        "-m", str(model_path),
        "-a", MODEL_ALIAS,
        "--host", "127.0.0.1",
        "--port", "18080",
        "--no-webui",
        "--jinja",
        "--no-context-shift",
        "-np", "1",
        "-c", str(CTX_SIZE),
        "--fit", "on",
        "--metrics",
    ]
    if has_gpu:
        params += ["-fa", "on"]
    if CTX_SIZE > 40960:
        params += ["--rope-scaling", "yarn", "--rope-scale", "2", "--yarn-orig-ctx", "32768"]
    if has_gpu and total_vram < 38000 and CTX_SIZE >= 32768:
        params += ["-ctk", "q4_0", "-ctv", "q4_0"]
    elif has_gpu and total_vram < 75000:
        params += ["-ctk", "q8_0", "-ctv", "q8_0"]
    if SESSION_KEY_FILE.exists():
        params += ["--api-key-file", str(SESSION_KEY_FILE)]

    llm_log = BASE_DIR / "llama-server.log"
    with llm_log.open("wb") as lf:
        proc = sp.Popen(params, stdout=lf, stderr=sp.STDOUT, stdin=sp.DEVNULL, env=env, start_new_session=True)
    (BASE_DIR / "llm.pid").write_text(str(proc.pid))

    for _ in range(210):
        if proc.poll() is not None:
            break
        try:
            with urllib.request.urlopen("http://127.0.0.1:18080/health", timeout=3) as r:
                if json.load(r).get("status") == "ok":
                    probe_gpu()
                    print(f"KOINO_LLM_READY {MODEL_ALIAS} ctx={CTX_SIZE}", flush=True)
                    break
        except OSError:
            pass
        time.sleep(2)
    else:
        print(llm_log.read_text(errors="replace")[-1800:], flush=True)
        _halt_pidfile("llm.pid", "llama-server")
        raise RuntimeError("llama-server failed to become healthy")

    if ENABLE_TTS:
        _halt_pidfile("tts.pid", "koino_tts_server.py")
        tts_script = Path("/content/koino_tts_server.py")
        if tts_script.exists():
            tts_env = {**os.environ, "KOINO_TTS_MODEL": TTS_MODEL, "KOINO_SESSION_KEY_FILE": str(SESSION_KEY_FILE)}
            tts_log = BASE_DIR / "tts-server.log"
            with tts_log.open("wb") as tf:
                tproc = sp.Popen([sys.executable, str(tts_script)], stdout=tf, stderr=sp.STDOUT, stdin=sp.DEVNULL, env=tts_env, start_new_session=True)
            (BASE_DIR / "tts.pid").write_text(str(tproc.pid))
            for _ in range(90):
                if tproc.poll() is not None:
                    break
                try:
                    with urllib.request.urlopen("http://127.0.0.1:18081/health", timeout=3) as r:
                        if r.status == 200:
                            print(f"KOINO_TTS_SERVER_READY {TTS_MODEL}", flush=True)
                            break
                except OSError:
                    pass
                time.sleep(2)


if __name__ == "__main__":
    start_servers()
