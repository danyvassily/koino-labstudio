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
import re
import shutil
import signal
import subprocess as sp
import sys
import tarfile
import time
import urllib.request
import urllib.parse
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
    if hf_tok and urllib.parse.urlparse(url).hostname=="huggingface.co":
        req.add_unredirected_header("Authorization", f"Bearer {hf_tok}")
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


_SHARD_RE = re.compile(r"^(.*)-(\d{5})-of-(\d{5})\.gguf$", re.IGNORECASE)


def resolve_hf_downloads(repo: str, filename: str):
    """Resolve one or more GGUF download targets (handles split `-00001-of-NNNNN.gguf` shards)."""
    if repo.startswith("http://") or repo.startswith("https://"):
        return [(repo, Path(repo.split("?")[0]).name or "model.gguf", None, None)]
    api_url = f"https://huggingface.co/api/models/{repo}?blobs=true"
    with urllib.request.urlopen(_request_with_optional_hf_auth(api_url), timeout=30) as f:
        meta = json.load(f)
    siblings = meta.get("siblings", [])
    rev = meta.get("sha") or "main"

    if filename.lower() == "auto":
        ggufs = [
            s for s in siblings
            if s.get("rfilename", "").lower().endswith(".gguf")
            and "mmproj" not in s.get("rfilename", "").lower()
        ]
        if not ggufs:
            raise RuntimeError(
                f"No .gguf file found in '{repo}' (llama-server requires GGUF weights). "
                f"Search Hugging Face for '{repo.split('/')[-1]}' with 'GGUF only' enabled."
            )
        primaries = [
            s for s in ggufs
            if not (m := _SHARD_RE.match(s.get("rfilename", ""))) or int(m.group(2)) == 1
        ]
        pool = primaries or ggufs
        pool.sort(
            key=lambda s: (
                0 if "q4" in s["rfilename"].lower() or "iq4" in s["rfilename"].lower() else 1,
                int(s.get("size") or (s.get("lfs") or {}).get("size") or 0),
            )
        )
        match = pool[0]
        filename = match["rfilename"]
    else:
        match = next((s for s in siblings if s.get("rfilename") == filename), None)

    if match is None:
        raise RuntimeError(f"File '{filename}' not found in Hugging Face repo '{repo}'")

    def _entry(sib):
        rf = sib["rfilename"]
        sz = sib.get("size") or (sib.get("lfs") or {}).get("size") or 0
        sh = (sib.get("lfs") or {}).get("sha256")
        return (f"https://huggingface.co/{repo}/resolve/{rev}/{rf}", rf, int(sz), sh)

    if shard_m := _SHARD_RE.match(filename):
        prefix, total_s = shard_m.group(1).lower(), shard_m.group(3)
        shards = []
        for s in siblings:
            rf = s.get("rfilename", "")
            if (sm := _SHARD_RE.match(rf)) and sm.group(1).lower() == prefix and sm.group(3) == total_s:
                shards.append((int(sm.group(2)), s))
        shards.sort(key=lambda item: item[0])
        expected_total = int(total_s)
        if [i for i,_ in shards] != list(range(1,expected_total+1)):
            raise RuntimeError(
                f"Incomplete multi-part GGUF '{shard_m.group(1)}': found {len(shards)}/{expected_total} parts"
            )
        return [_entry(s) for _, s in shards]

    return [_entry(match)]


def resolve_hf_file(repo: str, filename: str):
    return resolve_hf_downloads(repo, filename)[0]


def resolve_hf_mmproj(repo: str):
    """Find companion vision projector (`mmproj*.gguf`) for multimodal Hugging Face repos."""
    if repo.startswith("http://") or repo.startswith("https://"):
        return None
    api_url = f"https://huggingface.co/api/models/{repo}?blobs=true"
    try:
        with urllib.request.urlopen(_request_with_optional_hf_auth(api_url), timeout=30) as f:
            meta = json.load(f)
    except Exception:
        return None
    siblings = meta.get("siblings", [])
    rev = meta.get("sha") or "main"
    mmprojs = [
        s for s in siblings
        if s.get("rfilename", "").lower().endswith(".gguf")
        and "mmproj" in s.get("rfilename", "").lower()
    ]
    if not mmprojs:
        return None

    def _rank(sib):
        rf = sib["rfilename"].lower()
        sz = int(sib.get("size") or (sib.get("lfs") or {}).get("size") or 0)
        if rf == "mmproj-f16.gguf" or ("f16" in rf and "bf16" not in rf):
            return (0, sz)
        if rf == "mmproj-bf16.gguf" or "bf16" in rf:
            return (1, sz)
        if "q8_0" in rf:
            return (2, sz)
        return (3, sz)

    mmprojs.sort(key=_rank)
    best = mmprojs[0]
    rf = best["rfilename"]
    sz = best.get("size") or (best.get("lfs") or {}).get("size") or 0
    sh = (best.get("lfs") or {}).get("sha256")
    return (f"https://huggingface.co/{repo}/resolve/{rev}/{rf}", rf, int(sz), sh)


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


_ERR_INDICATORS = (
    "error:",
    "ggml_assert",
    "ggml_abort",
    "failed",
    "unknown",
    "invalid",
    "out of memory",
    "cuda error",
    "unsupported",
    "cannot",
    "fatal",
    "exception",
)
_SECRET_TOKEN_RE = re.compile(r"(?:Bearer\s+\S+|(?:sk|hf)_[A-Za-z0-9_\-]{6,}|sk-[A-Za-z0-9_\-]{6,})", re.IGNORECASE)


def _extract_error_summary(log_text: str) -> str:
    lines = [ln.strip() for ln in (log_text or "").splitlines() if ln.strip()]
    chosen = ""
    for ln in reversed(lines):
        low = ln.lower()
        if any(ind in low for ind in _ERR_INDICATORS):
            chosen = ln
            break
    if not chosen and lines:
        chosen = lines[-1]
    if not chosen:
        return "no log output"
    cleaned = " ".join(chosen.split())
    cleaned = _SECRET_TOKEN_RE.sub("[redacted]", cleaned)
    return cleaned[:220]


def _build_safe_params(params: list[str]) -> list[str]:
    drop_with_value = {
        "-ctk",
        "-ctv",
        "--cache-reuse",
        "--slot-prompt-similarity",
        "--cache-ram",
        "-b",
        "-ub",
        "-ngl",
    }
    out: list[str] = []
    i = 0
    while i < len(params):
        tok = params[i]
        if tok in drop_with_value:
            i += 2
            continue
        if tok == "-fa" and i + 1 < len(params) and params[i + 1] == "on":
            out.extend(["-fa", "auto"])
            i += 2
            continue
        if tok == "--fit" and i + 1 < len(params) and params[i + 1] == "off":
            out.extend(["--fit", "on"])
            i += 2
            continue
        out.append(tok)
        i += 1
    return out


def _launch_and_wait_llama(params: list[str], env: dict, llm_log: Path):
    _halt_pidfile("llm.pid", "llama-server")
    with llm_log.open("wb") as lf:
        proc = sp.Popen(params, stdout=lf, stderr=sp.STDOUT, stdin=sp.DEVNULL, env=env, start_new_session=True)
    (BASE_DIR / "llm.pid").write_text(str(proc.pid))

    for _ in range(210):
        rc = proc.poll()
        if rc is not None:
            tail = llm_log.read_text(errors="replace")[-2500:] if llm_log.exists() else ""
            return False, rc, tail, proc
        try:
            with urllib.request.urlopen("http://127.0.0.1:18080/health", timeout=3) as r:
                if json.load(r).get("status") == "ok":
                    probe_gpu()
                    print(f"KOINO_LLM_READY {MODEL_ALIAS} ctx={CTX_SIZE}", flush=True)
                    return True, 0, "", proc
        except OSError:
            pass
        time.sleep(2)

    _halt_pidfile("llm.pid", "llama-server")
    tail = llm_log.read_text(errors="replace")[-2500:] if llm_log.exists() else ""
    return False, -1, tail, proc


def start_servers():
    import autotune
    cold=time.monotonic()
    policy=json.loads(os.getenv("KOINO_POLICY","{}"))
    BASE_DIR.mkdir(parents=True, mode=0o700, exist_ok=True)
    MODELS_DIR.mkdir(parents=True, mode=0o700, exist_ok=True)
    total_vram, _, has_gpu = probe_gpu()
    downloads = resolve_hf_downloads(MODEL_REPO, MODEL_FILE)
    mmproj_entry = resolve_hf_mmproj(MODEL_REPO)
    stage_list = downloads + ([mmproj_entry] if mmproj_entry else [])
    import smart_cache
    print("KOINO_STAGE downloading",flush=True)
    with ThreadPoolExecutor(3 if ENABLE_TTS else 2) as pool:
        fut_bin = pool.submit(ensure_llama_server, has_gpu)
        fut_model = pool.submit(smart_cache.stage, MODELS_DIR, MODEL_REPO, stage_list, policy, _request_with_optional_hf_auth)
        fut_tts = pool.submit(prepare_tts) if ENABLE_TTS else None
        exe, env = fut_bin.result()
        target_dir, cache_report = fut_model.result()
        model_path=target_dir/Path(downloads[0][1]).name
        if fut_tts is not None:
            fut_tts.result()

    (BASE_DIR / "model-path").write_text(str(model_path))

    _halt_pidfile("llm.pid", "llama-server")
    _halt_pidfile("tts.pid", "koino_tts_server.py")
    env.pop("HF_TOKEN", None)
    if SESSION_KEY_FILE.exists():
        SESSION_KEY_FILE.chmod(0o600)

    print("KOINO_STAGE loading",flush=True)
    hw=autotune.hardware(BASE_DIR)
    meta=autotune.inspect([target_dir/Path(item[1]).name for item in downloads])
    flags=sp.check_output([str(exe),"--help"],env=env,text=True,timeout=60)
    plan_policy={**policy,'has_mmproj':bool(mmproj_entry)}
    tuned, tuning=autotune.plan(meta,hw,CTX_SIZE,ENABLE_TTS,plan_policy,flags)
    verdict=policy.get('spec_verdict',{}).get(MODEL_REPO+'/'+MODEL_FILE)
    feature_args,features=autotune.features(meta,flags,policy,verdict)
    tuned+=feature_args
    tuning.update(features)
    loading=time.monotonic()
    params = [
        str(exe),
        "-m", str(model_path),
        "-a", MODEL_ALIAS,
        "--host", "127.0.0.1",
        "--port", "18080",
        "--no-webui",
        "--jinja",
        "--no-context-shift",
        *tuned,
        "--fit", "off" if tuning.get("profile") == "FAST" and tuning.get("full_gpu") is True else "on",
        "--metrics",
    ]
    if SESSION_KEY_FILE.exists():
        params += ["--api-key-file", str(SESSION_KEY_FILE)]
    mmproj_used = None
    if mmproj_entry and ("--mmproj" in flags or "-mm " in flags):
        mmproj_path = target_dir / Path(mmproj_entry[1]).name
        if mmproj_path.is_file():
            params += ["--mmproj", str(mmproj_path)]
            mmproj_used = mmproj_entry[1]
            print(f"KOINO_VISION_MMPROJ {mmproj_used}", flush=True)

    llm_log = BASE_DIR / "llama-server.log"
    ok, rc, tail, proc = _launch_and_wait_llama(params, env, llm_log)
    if not ok:
        summary = _extract_error_summary(tail)
        print(f"KOINO_DIAG Primary llama-server failed (rc={rc}): {summary}", flush=True)
        safe_params = _build_safe_params(params)
        if safe_params != params:
            print("KOINO_DIAG Retrying llama-server in safe compatibility mode...", flush=True)
            ok, rc, tail, proc = _launch_and_wait_llama(safe_params, env, llm_log)
            if ok:
                tuning["safe_fallback"] = True
    if not ok:
        diag_lines = [ln.strip() for ln in (tail or "").splitlines() if ln.strip()][-12:]
        for dl in diag_lines:
            cleaned_dl = _SECRET_TOKEN_RE.sub("[redacted]", " ".join(dl.split()))[:240]
            print(f"KOINO_DIAG {cleaned_dl}", flush=True)
        err_msg = f"llama-server failed (rc={rc}): {_extract_error_summary(tail)}"
        print(f"KOINO_ERROR {err_msg}", flush=True)
        raise RuntimeError(err_msg)

    llm_ready=time.monotonic()
    tts_ready=False
    if ENABLE_TTS:
        _halt_pidfile("tts.pid", "koino_tts_server.py")
        tts_script = Path("/content/koino_tts_server.py")
        if tts_script.exists():
            tts_env = {**os.environ, "KOINO_TTS_MODEL": TTS_MODEL, "KOINO_SESSION_KEY_FILE": str(SESSION_KEY_FILE)}
            tts_env.pop("HF_TOKEN", None)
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
                            tts_ready=True
                            print(f"KOINO_TTS_SERVER_READY {TTS_MODEL}", flush=True)
                            break
                except OSError:
                    pass
                time.sleep(2)


    after=autotune.hardware(BASE_DIR)
    # Sample while this specific llama-server process lives, without an extra listening port.
    sampler = """
import sys, time, os, json
from pathlib import Path
from autotune import hardware
base=Path(sys.argv[1])
pid = sys.argv[2]
peak = 0
while (base/'llm.pid').read_text() == pid and Path('/proc',pid).exists():
    h=hardware(base)
    peak=max(peak,h.get('total_mib',0)-h.get('free_mib',0))
    h.update(sample_at=int(time.time()),peak_used_mib=peak)
    tmp=base/('sample-'+pid+'.tmp')
    tmp.write_text(json.dumps(h))
    tmp.replace(base/'sample.json')
    time.sleep(10)
"""
    sp.Popen([sys.executable,'-c',sampler,str(BASE_DIR),str(proc.pid)],cwd='/content',
             env=env,stdin=sp.DEVNULL,stdout=sp.DEVNULL,stderr=sp.DEVNULL,start_new_session=True)
    report=dict(voice_ready=tts_ready,vision_mmproj=mmproj_used,cache=cache_report,before=hw,after=after,model=meta,plan=tuning,load_s=llm_ready-loading,cold_s=time.monotonic()-cold)
    print("KOINO_REPORT "+json.dumps(report,separators=(',',':')),flush=True)


if __name__ == "__main__":
    try:
        start_servers()
    except Exception as exc:
        print(f"KOINO_ERROR {type(exc).__name__}: {_SECRET_TOKEN_RE.sub('[redacted]', str(exc))[:240]}", flush=True)
        raise
