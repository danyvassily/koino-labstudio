"""Unit tests for KOINO labstudio's Colab Python bootstrap scripts."""

import importlib.util
import io
import json
import py_compile
import sys
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent


def load_colab_server():
    spec = importlib.util.spec_from_file_location("koino_colab_server", HERE / "koino_colab_server.py")
    mod = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(mod)
    return mod


class TestColabBootstrap(unittest.TestCase):
    def test_bootstrap_python_files_compile_cleanly(self):
        py_compile.compile(str(HERE / "koino_colab_server.py"), doraise=True)
        py_compile.compile(str(HERE / "koino_tts_server.py"), doraise=True)

    def test_resolve_hf_file_handles_none_sizes_and_prefers_q4(self):
        mod = load_colab_server()
        fake_meta = {
            "sha": "deadbeef1234",
            "siblings": [
                {"rfilename": "README.md", "size": 100},
                {"rfilename": "Model-Q8_0.gguf", "size": None, "lfs": {"size": 14000000000, "sha256": "aaa"}},
                {"rfilename": "Model-IQ4_XS.gguf", "size": None, "lfs": {"size": 8000000000, "sha256": "bbb"}},
                {"rfilename": "Model-Q5_K_M.gguf", "size": 9500000000},
            ],
        }
        fake_resp = io.BytesIO(json.dumps(fake_meta).encode("utf-8"))
        fake_resp.__enter__ = lambda s: s
        fake_resp.__exit__ = lambda s, *a: False

        with mock.patch.object(mod.urllib.request, "urlopen", return_value=fake_resp):
            url, fname, size, sha = mod.resolve_hf_file("org/Model-GGUF", "auto")

        self.assertEqual(fname, "Model-IQ4_XS.gguf")
        self.assertEqual(size, 8000000000)
        self.assertEqual(sha, "bbb")
        self.assertEqual(url, "https://huggingface.co/org/Model-GGUF/resolve/deadbeef1234/Model-IQ4_XS.gguf")

    def test_resolve_hf_file_raises_helpful_error_when_no_gguf(self):
        mod = load_colab_server()
        fake_meta = {
            "sha": "main",
            "siblings": [
                {"rfilename": "model.safetensors", "size": 5000000000},
                {"rfilename": "config.json", "size": 800},
            ],
        }
        fake_resp = io.BytesIO(json.dumps(fake_meta).encode("utf-8"))
        fake_resp.__enter__ = lambda s: s
        fake_resp.__exit__ = lambda s, *a: False

        with mock.patch.object(mod.urllib.request, "urlopen", return_value=fake_resp):
            with self.assertRaises(RuntimeError) as ctx:
                mod.resolve_hf_file("huihui-ai/Qwen3-14B-abliterated", "auto")
        self.assertIn("GGUF", str(ctx.exception))

    def test_resolve_hf_file_accepts_direct_url(self):
        mod = load_colab_server()
        url, fname, size, sha = mod.resolve_hf_file("https://example.org/weights/custom.gguf?download=1", "ignored")
        self.assertEqual(url, "https://example.org/weights/custom.gguf?download=1")
        self.assertEqual(fname, "custom.gguf")
        self.assertIsNone(size)
        self.assertIsNone(sha)

    def test_resolve_hf_downloads_collects_all_gguf_shards(self):
        mod = load_colab_server()
        fake_meta = {
            "sha": "rev999",
            "siblings": [
                {"rfilename": "Mega-IQ4_XS-00002-of-00003.gguf", "size": 2000, "lfs": {"sha256": "s2"}},
                {"rfilename": "Mega-IQ4_XS-00003-of-00003.gguf", "size": 1500, "lfs": {"sha256": "s3"}},
                {"rfilename": "Mega-IQ4_XS-00001-of-00003.gguf", "size": 1800, "lfs": {"sha256": "s1"}},
            ],
        }
        fake_resp = io.BytesIO(json.dumps(fake_meta).encode("utf-8"))
        fake_resp.__enter__ = lambda s: s
        fake_resp.__exit__ = lambda s, *a: False

        with mock.patch.object(mod.urllib.request, "urlopen", return_value=fake_resp):
            downloads = mod.resolve_hf_downloads("org/Mega-GGUF", "auto")

        self.assertEqual(len(downloads), 3)
        self.assertEqual([d[1] for d in downloads], [
            "Mega-IQ4_XS-00001-of-00003.gguf",
            "Mega-IQ4_XS-00002-of-00003.gguf",
            "Mega-IQ4_XS-00003-of-00003.gguf",
        ])
        self.assertEqual(sum(d[2] for d in downloads), 5300)

    def test_auto_skips_mmproj_and_resolve_hf_mmproj_prefers_f16(self):
        mod = load_colab_server()
        fake_meta = {
            "sha": "rev42",
            "siblings": [
                {"rfilename": "mmproj-F32.gguf", "size": 210000000, "lfs": {"sha256": "f32"}},
                {"rfilename": "mmproj-BF16.gguf", "size": 180000000, "lfs": {"sha256": "bf16"}},
                {"rfilename": "mmproj-F16.gguf", "size": 180000000, "lfs": {"sha256": "f16"}},
                {"rfilename": "gemma-4-12b-it-Q4_K_M.gguf", "size": 7120000000, "lfs": {"sha256": "main"}},
            ],
        }

        def _fake_open(*args, **kwargs):
            resp = io.BytesIO(json.dumps(fake_meta).encode("utf-8"))
            resp.__enter__ = lambda s: s
            resp.__exit__ = lambda s, *a: False
            return resp

        with mock.patch.object(mod.urllib.request, "urlopen", side_effect=_fake_open):
            downloads = mod.resolve_hf_downloads("unsloth/gemma-4-12b-it-GGUF", "auto")
            mm = mod.resolve_hf_mmproj("unsloth/gemma-4-12b-it-GGUF")

        self.assertEqual(downloads[0][1], "gemma-4-12b-it-Q4_K_M.gguf")
        self.assertIsNotNone(mm)
        self.assertEqual(mm[1], "mmproj-F16.gguf")
        self.assertEqual(mm[3], "f16")

        empty_meta = {"sha": "rev1", "siblings": [{"rfilename": "model-Q4_K_M.gguf", "size": 100}]}
        def _empty_open(*args, **kwargs):
            resp = io.BytesIO(json.dumps(empty_meta).encode("utf-8"))
            resp.__enter__ = lambda s: s
            resp.__exit__ = lambda s, *a: False
            return resp
        with mock.patch.object(mod.urllib.request, "urlopen", side_effect=_empty_open):
            self.assertIsNone(mod.resolve_hf_mmproj("org/text-only-GGUF"))

    def test_extract_error_summary_and_safe_params_fallback(self):
        mod = load_colab_server()
        log = (
            "llama_model_loader: loaded meta data\n"
            "ggml_cuda_init: found 1 CUDA devices\n"
            "error: invalid argument with token sk-koino-secretvalue123456 and hf_abcdef123456\n"
            "exiting\n"
        )
        summary = mod._extract_error_summary(log)
        self.assertIn("invalid argument", summary)
        self.assertNotIn("sk-koino-secretvalue123456", summary)
        self.assertNotIn("hf_abcdef123456", summary)
        self.assertIn("[redacted]", summary)

        params = [
            "/content/bin/llama-server",
            "-m", "/content/models/gemma.gguf",
            "-a", "gemma4-12b-it",
            "--host", "127.0.0.1",
            "--port", "18080",
            "--no-webui",
            "--jinja",
            "--no-context-shift",
            "-np", "1",
            "-c", "32768",
            "-fa", "on",
            "-ctk", "q4_0",
            "-ctv", "q4_0",
            "-b", "2048",
            "-ub", "1024",
            "-ngl", "999",
            "--cache-reuse", "256",
            "--slot-prompt-similarity", "0.5",
            "--cache-ram", "1024",
            "--fit", "off",
            "--metrics",
            "--api-key-file", "/content/koino-session.key",
            "--mmproj", "/content/models/mmproj-F16.gguf",
        ]
        safe = mod._build_safe_params(params)
        for dropped in ("-ctk", "-ctv", "-b", "-ub", "-ngl", "--cache-reuse", "--slot-prompt-similarity", "--cache-ram"):
            self.assertNotIn(dropped, safe)
        self.assertEqual(safe[safe.index("-fa") + 1], "auto")
        self.assertEqual(safe[safe.index("--fit") + 1], "on")
        for kept in ("-m", "-a", "--host", "--port", "--no-webui", "--jinja", "--no-context-shift", "-np", "-c", "--metrics", "--api-key-file", "--mmproj"):
            self.assertIn(kept, safe)


class TestPrivateFileKeyring(unittest.TestCase):
    def test_roundtrip_is_0600_and_never_uses_macos_keychain(self):
        import os
        import stat
        import tempfile

        spec = importlib.util.spec_from_file_location("koino_keyring", HERE / "koino_keyring.py")
        mod = importlib.util.module_from_spec(spec)
        assert spec and spec.loader
        spec.loader.exec_module(mod)
        src = (HERE / "koino_keyring.py").read_text(encoding="utf-8")
        self.assertNotIn("macOS.Keyring", src)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "secrets" / "colab_oauth.json"
            with mock.patch.dict(os.environ, {"KOINO_KEYRING_FILE": str(path)}):
                kr = mod.PrivateFileKeyring()
                self.assertEqual(kr.priority, 10)
                self.assertIsNone(kr.get_password("google-colab-cli", "oauth_token"))
                kr.set_password("google-colab-cli", "oauth_token", "tok-test")
                self.assertEqual(kr.get_password("google-colab-cli", "oauth_token"), "tok-test")
                self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o600)
                kr.delete_password("google-colab-cli", "oauth_token")
                self.assertIsNone(kr.get_password("google-colab-cli", "oauth_token"))
                self.assertEqual(json.loads(path.read_text()), {})


if __name__ == "__main__":
    unittest.main(verbosity=2)
