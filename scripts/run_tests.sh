#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== 1/5 Rust daemon unit & integration tests ==="
(cd "$ROOT/daemon" && cargo test)

echo "=== 2/5 Python Colab bootstrap unit tests ==="
python3 -B -m unittest discover -s "$ROOT/daemon/src/bootstrap" -p 'test_*.py'

echo "=== 3/5 Swift 6 UI & model contract unit tests ==="
mkdir -p "$ROOT/dist/staging"
TEST_BIN="$ROOT/dist/staging/AppUnitTests"
SWIFT_SRCS=()
while IFS= read -r line; do
  if [[ "$(basename "$line")" != "App.swift" ]]; then
    SWIFT_SRCS+=("$line")
  fi
done < <(find "$ROOT/app/Sources" -maxdepth 1 -name '*.swift' | LC_ALL=C sort)

swiftc -O -parse-as-library -swift-version 6 \
  -framework SwiftUI -framework AppKit -framework Foundation -framework UniformTypeIdentifiers \
  -framework Security \
  "${SWIFT_SRCS[@]}" \
  "$ROOT/app/Tests/AppUnitTests.swift" \
  -o "$TEST_BIN"

"$TEST_BIN"

echo "=== 4/5 Isolated daemon E2E smoke test (--no-colab) ==="
SMOKE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/koino-smoke.XXXXXX")"
DAEMON_PID=""
cleanup() {
  if [[ -n "$DAEMON_PID" ]]; then kill "$DAEMON_PID" 2>/dev/null || true; fi
  rm -rf "$SMOKE_DIR"
}
trap cleanup EXIT

cat > "$SMOKE_DIR/config.json" <<JSON
{
  "language": "en",
  "appearance_mode": "dark",
  "onboarding_completed": true,
  "execution_mode": "colab",
  "gpu_type": "T4",
  "high_mem": false,
  "context_length": 32768,
  "model_preset_id": "qwen3-14b-iq4",
  "model_source": "huggingface",
  "model_repo": "unsloth/Qwen3-14B-GGUF",
  "model_file": "Qwen3-14B-IQ4_XS.gguf",
  "model_alias": "qwen3-14b",
  "model_vram_gb": 8.2,
  "enable_tts": false,
  "tts_model": "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice",
  "use_drive_cache": false,
  "idle_timeout_seconds": 1200,
  "auto_wake": true,
  "llm_listen_port": 18680,
  "tts_listen_port": 18681,
  "control_port": 18689,
  "llm_upstream_port": 18780,
  "tts_upstream_port": 18781,
  "remote_mcp_url": null
}
JSON

DAEMON_BIN="$ROOT/daemon/target/release/koino-labstudio-daemon"
if [[ ! -x "$DAEMON_BIN" ]]; then
  DAEMON_BIN="$ROOT/dist/staging/koino-labstudio-daemon"
fi

KOINO_DATA_DIR="$SMOKE_DIR" "$DAEMON_BIN" --no-colab --control-port 18689 > "$SMOKE_DIR/daemon.log" 2>&1 &
DAEMON_PID=$!

KOINO_DATA_DIR="$SMOKE_DIR" python3 - <<'PY'
import json, time, urllib.error, urllib.request
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
for _ in range(150):
    try:
        with opener.open("http://127.0.0.1:18689/health", timeout=1) as r:
            if r.status == 200:
                break
    except Exception:
        time.sleep(0.2)
else:
    raise SystemExit("SMOKE_DAEMON_UNREACHABLE")

for url in ("http://127.0.0.1:18689/status","http://127.0.0.1:18689/lab"):
    try:
        opener.open(urllib.request.Request(url,headers={"Authorization":"Bearer wrong"}),timeout=2)
        raise AssertionError("Invalid credential accepted")
    except urllib.error.HTTPError as error:
        assert error.code == 401
t0 = time.monotonic()
import os,pathlib
opener.addheaders = [("Authorization","Bearer "+(pathlib.Path(os.environ["KOINO_DATA_DIR"])/"admin.key").read_text().strip())]
with opener.open("http://127.0.0.1:18689/status", timeout=2) as r:
    st = json.loads(r.read().decode())
    dt_ms = (time.monotonic() - t0) * 1000.0
    assert st["version"] == "2.2.0", st["version"]
    assert "claude_mcp_ready" in st["prerequisites"]
    assert st["prerequisites"]["secret_vault_ready"] is True
    assert dt_ms < 250.0, f"/status too slow: {dt_ms:.1f}ms"
    print(f"SMOKE_STATUS_OK ({dt_ms:.1f} ms)")

with opener.open("http://127.0.0.1:18689/models/catalog?q=&source=all&gguf=1&sort=trending&limit=20", timeout=10) as r:
    cat = json.loads(r.read().decode())
    assert "items" in cat and len(cat["items"]) > 0, "Empty catalog"
    assert "has_more" in cat and "total_returned" in cat, cat.keys()
    assert all("compat_status" in it for it in cat["items"])
    print(f"SMOKE_CATALOG_OK ({cat['total_returned']} items, has_more={cat['has_more']})")

req_tok = urllib.request.Request("http://127.0.0.1:18689/secrets/hf-token", data=b'{"value":"hf_dummy_smoke_token"}', method="POST")
with opener.open(req_tok, timeout=10) as r:
    tok_st = json.loads(r.read().decode())
    assert tok_st["prerequisites"]["hf_token_present"] is True
req_del = urllib.request.Request("http://127.0.0.1:18689/secrets/hf-token", method="DELETE")
with opener.open(req_del, timeout=10) as r:
    del_st = json.loads(r.read().decode())
    assert del_st["prerequisites"]["hf_token_present"] is False
print("SMOKE_VAULT_0600_OK")

req_unconf = urllib.request.Request("http://127.0.0.1:18689/runtime/start", data=b'{"confirmed":false}', method="POST")
try:
    opener.open(req_unconf, timeout=2)
    raise SystemExit("Expected 400 for unconfirmed GPU start")
except urllib.error.HTTPError as e:
    assert e.code == 400
    print("SMOKE_CONFIRMATION_GATE_OK (400)")

req_vram = urllib.request.Request("http://127.0.0.1:18689/vram/check", data=b'{"gpu_type":"L4","model_vram_gb":17.8,"context_length":32768,"enable_tts":false}', method="POST")
with opener.open(req_vram, timeout=2) as r:
    vf = json.loads(r.read().decode())
    assert vf["status"] in ("ok", "tight"), vf
    print(f"SMOKE_VRAM_OK ({vf['status']}, {vf['estimated_vram_gb']} GB)")
PY

KOINO_DATA_DIR="$SMOKE_DIR" python3 - "$DAEMON_BIN" <<'PY'
import json, subprocess, sys
bin_path = sys.argv[1]

cli_st = subprocess.run([bin_path, "status", "--port", "18689", "--json"], capture_output=True, text=True, check=True)
assert json.loads(cli_st.stdout)["version"] == "2.2.0"

for name in ("diagnostics","gpu","latency","cache","budget","performance","profiles","optimize","benchmark","engines","advisor","compare","keys"):
    out = subprocess.run([bin_path,name,"--port","18689"],capture_output=True,text=True,check=True)
    json.loads(out.stdout)
for args in (["benchmark","--units","0.1"],["budget","--settings",'{"session_cu":6}'],["optimize","--confirm","--settings",'{"slots":3}']):
    assert subprocess.run([bin_path,*args,"--port","18689"],capture_output=True).returncode != 0
cli_gate = subprocess.run([bin_path, "start", "--port", "18689"], capture_output=True, text=True)
assert cli_gate.returncode != 0

mcp_in = "\n".join([
    json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    json.dumps({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    json.dumps({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"koino_budget","arguments":{}}}),
    json.dumps({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "koino_status", "arguments": {}}}),
]) + "\n"
mcp_proc = subprocess.run([bin_path, "--mcp", "--control-port", "18689"], input=mcp_in, capture_output=True, text=True, check=True)
lines = [json.loads(l) for l in mcp_proc.stdout.strip().splitlines()]
assert len(lines) == 4, lines
assert "policy" in json.loads(lines[2]["result"]["content"][0]["text"])
assert lines[0]["result"]["serverInfo"]["version"] == "2.2.0"
assert len(lines[1]["result"]["tools"]) == 26
assert lines[2]["result"]["isError"] is False
assert "2.2.0" in lines[3]["result"]["content"][0]["text"]
print("SMOKE_CLI_AND_MCP_STDIO_OK (26 tools)")
PY

echo "=== 5/5 Open-source hygiene audit (secrets & personal paths) ==="
if grep -rnE --exclude-dir=__pycache__ "Hermes-Qwen-Colab-prive|hermes-qwen|/Users/[A-Za-z0-9_.-]+|ghp_[A-Za-z0-9]{15,}|gho_[A-Za-z0-9]{15,}|hf_[A-Za-z0-9]{15,}|sk-[A-Za-z0-9]{20,}|AIza[0-9A-Za-z_-]{20,}" \
    app/ daemon/src/ scripts/build.sh scripts/package_dmg.sh scripts/make_icns.swift scripts/setup_local_cert.sh README.md README.fr.md 2>/dev/null | grep -v "hf_dummy_"; then
  echo "HYGIENE_AUDIT_FAILED" >&2
  exit 1
fi
echo "HYGIENE_AUDIT_OK"
echo "ALL_TESTS_OK"
