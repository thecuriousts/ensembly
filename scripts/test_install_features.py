#!/usr/bin/env python3
"""Source-build and release-asset feature preservation for scripts/install.sh.

Stubs cargo (and git, for --update) so the test never compiles the kernel.
"""
from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import tarfile
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
INSTALL = REPO / "scripts" / "install.sh"
TAG = "ensembly-cli--v9.9.9"
VER = "9.9.9"
TARGET = "x86_64-unknown-linux-gnu"
ASSET = f"ensembly-{VER}-{TARGET}.tar.gz"

OLD_WITH_APPS = """\
#!/bin/sh
case "$1" in
  version) exit 0 ;;
  features) exit 2 ;;
  apps) exit 0 ;;
  *) exit 2 ;;
esac
"""

NEW_FEATURES_CMD = """\
#!/bin/sh
case "$1" in
  version) exit 0 ;;
  features)
    printf '%s\\n' opportunity-finder
    exit 0
    ;;
  *) exit 2 ;;
esac
"""

UNREADABLE = """\
#!/bin/sh
case "$1" in
  version) exit 0 ;;
  *) exit 1 ;;
esac
"""

RELEASE_WITHOUT_PACK = """\
#!/bin/sh
case "$1" in
  version) printf '%s\\n' v; exit 0 ;;
  features) exit 2 ;;
  apps) exit 2 ;;
  *) exit 2 ;;
esac
"""


def write_exe(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(0o755)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def build_tarball_bytes(body: bytes) -> bytes:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        inner = root / f"ensembly-{VER}-{TARGET}"
        inner.mkdir()
        binary = inner / "ensembly"
        binary.write_bytes(body)
        binary.chmod(0o755)
        arc = root / ASSET
        with tarfile.open(arc, "w:gz") as tar:
            tar.add(inner, arcname=inner.name)
        return arc.read_bytes()


class InstallFeatures(unittest.TestCase):
    def run_source(
        self,
        ensembly_body: str,
        *,
        features_file: str | None = None,
        extra: list[str] | None = None,
    ) -> tuple[subprocess.CompletedProcess[str], str, Path]:
        root = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: shutil.rmtree(root, ignore_errors=True))
        prefix = root / "prefix"
        home = root / "home"
        home.mkdir()
        stub = root / "stub"
        cargo_log = root / "cargo.args"
        write_exe(prefix / "bin" / "ensembly", ensembly_body)
        if features_file is not None:
            (prefix / "bin" / "ensembly-features").write_text(features_file)
        write_exe(
            stub / "cargo",
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$CARGO_ARGS\"\nexit 0\n",
        )
        write_exe(stub / "git", "#!/bin/sh\nexit 0\n")
        env = os.environ.copy()
        env.pop("ENSEMBLY_FEATURES", None)
        env["HOME"] = str(home)
        env["CARGO_ARGS"] = str(cargo_log)
        env["PATH"] = f"{stub}{os.pathsep}{env.get('PATH', '')}"
        args = [
            "sh",
            str(INSTALL),
            "--harness",
            "cli",
            "--prefix",
            str(prefix),
            "--update",
            "--from-source",
        ]
        if extra:
            args.extend(extra)
        proc = subprocess.run(
            args,
            cwd=REPO,
            env=env,
            capture_output=True,
            text=True,
        )
        logged = cargo_log.read_text() if cargo_log.exists() else ""
        return proc, logged, prefix

    def assert_kept(self, proc: subprocess.CompletedProcess[str], logged: str, prefix: Path) -> None:
        combined = proc.stdout + proc.stderr
        self.assertEqual(proc.returncode, 0, combined)
        self.assertIn("--features opportunity-finder", logged)
        self.assertNotIn("features unknown", proc.stderr)
        self.assertNotIn("dropped features", proc.stderr)
        recorded = (prefix / "bin" / "ensembly-features").read_text()
        self.assertIn("opportunity-finder", recorded)

    def test_apps_help_keeps_opportunity_finder(self) -> None:
        proc, logged, prefix = self.run_source(OLD_WITH_APPS)
        self.assert_kept(proc, logged, prefix)

    def test_features_command_keeps_opportunity_finder(self) -> None:
        proc, logged, prefix = self.run_source(NEW_FEATURES_CMD)
        self.assert_kept(proc, logged, prefix)

    def test_recorded_file_used_when_binary_probe_fails(self) -> None:
        proc, logged, prefix = self.run_source(
            UNREADABLE,
            features_file="# ensembly cargo features, one name per line\nopportunity-finder\n",
        )
        self.assert_kept(proc, logged, prefix)

    def test_unknown_features_warn_and_do_not_invent_a_list(self) -> None:
        proc, logged, prefix = self.run_source(UNREADABLE)
        combined = proc.stdout + proc.stderr
        self.assertEqual(proc.returncode, 0, combined)
        self.assertIn("features unknown", proc.stderr)
        self.assertIn("opportunity-finder", proc.stderr)
        self.assertIn("--from-source --features", proc.stderr)
        self.assertNotIn("--features", logged)
        recorded = prefix / "bin" / "ensembly-features"
        text = recorded.read_text() if recorded.exists() else ""
        self.assertNotIn("opportunity-finder", text)

    def test_explicit_features_override(self) -> None:
        proc, logged, _prefix = self.run_source(
            OLD_WITH_APPS.replace("apps) exit 0", "apps) exit 2"),
            extra=["--features", "opportunity-finder"],
        )
        combined = proc.stdout + proc.stderr
        self.assertEqual(proc.returncode, 0, combined)
        self.assertIn("--features opportunity-finder", logged)
        self.assertNotIn("features unknown", proc.stderr)
        self.assertNotIn("dropped features", proc.stderr)


class ReleaseHandler(BaseHTTPRequestHandler):
    asset_body: bytes = b""
    sums_body: bytes = b""

    def log_message(self, _format, *_args):
        return

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path == "/releases/latest":
            self.send_response(302)
            self.send_header("Location", f"/releases/tag/{TAG}")
            self.end_headers()
            return
        if path == f"/releases/tag/{TAG}":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"release")
            return
        if path == f"/releases/download/{TAG}/{ASSET}":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(ReleaseHandler.asset_body)
            return
        if path == f"/releases/download/{TAG}/SHA256SUMS":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(ReleaseHandler.sums_body)
            return
        self.send_response(404)
        self.end_headers()


class InstallReleaseDropsFeature(unittest.TestCase):
    def test_release_asset_without_pack_warns(self) -> None:
        body = RELEASE_WITHOUT_PACK.encode()
        asset = build_tarball_bytes(body)
        ReleaseHandler.asset_body = asset
        ReleaseHandler.sums_body = f"{sha256_bytes(asset)}  {ASSET}\n".encode()
        server = ThreadingHTTPServer(("127.0.0.1", 0), ReleaseHandler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        port = server.server_address[1]
        root = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: shutil.rmtree(root, ignore_errors=True))
        prefix = root / "prefix"
        try:
            write_exe(prefix / "bin" / "ensembly", OLD_WITH_APPS)
            env = os.environ.copy()
            env.pop("ENSEMBLY_FEATURES", None)
            env["HOME"] = str(root / "home")
            Path(env["HOME"]).mkdir()
            env["ENSEMBLY_RELEASE_REPO"] = f"http://127.0.0.1:{port}"
            stub = root / "stub"
            cargo_log = root / "cargo.args"
            write_exe(
                stub / "cargo",
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$CARGO_ARGS\"\nexit 1\n",
            )
            env["CARGO_ARGS"] = str(cargo_log)
            env["PATH"] = f"{stub}{os.pathsep}{env.get('PATH', '')}"
            proc = subprocess.run(
                ["sh", str(INSTALL), "--harness", "cli", "--prefix", str(prefix)],
                cwd=REPO,
                env=env,
                capture_output=True,
                text=True,
            )
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=5)
        combined = proc.stdout + proc.stderr
        self.assertEqual(proc.returncode, 0, combined)
        self.assertIn("release asset", proc.stdout)
        self.assertNotIn("building from source", combined)
        self.assertIn("dropped features: opportunity-finder", proc.stderr)
        self.assertIn("--from-source --features opportunity-finder", proc.stderr)
        self.assertFalse(cargo_log.exists())

    def test_release_drop_then_source_update_restores_opportunity_finder(self) -> None:
        body = RELEASE_WITHOUT_PACK.encode()
        asset = build_tarball_bytes(body)
        ReleaseHandler.asset_body = asset
        ReleaseHandler.sums_body = f"{sha256_bytes(asset)}  {ASSET}\n".encode()
        server = ThreadingHTTPServer(("127.0.0.1", 0), ReleaseHandler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        port = server.server_address[1]
        root = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: shutil.rmtree(root, ignore_errors=True))
        prefix = root / "prefix"
        cargo_log = root / "cargo.args"
        try:
            write_exe(prefix / "bin" / "ensembly", OLD_WITH_APPS)
            stub = root / "stub"
            write_exe(
                stub / "cargo",
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$CARGO_ARGS\"\nexit 0\n",
            )
            write_exe(stub / "git", "#!/bin/sh\nexit 0\n")
            env = os.environ.copy()
            env.pop("ENSEMBLY_FEATURES", None)
            env["HOME"] = str(root / "home")
            Path(env["HOME"]).mkdir()
            env["ENSEMBLY_RELEASE_REPO"] = f"http://127.0.0.1:{port}"
            env["CARGO_ARGS"] = str(cargo_log)
            env["PATH"] = f"{stub}{os.pathsep}{env.get('PATH', '')}"
            release = subprocess.run(
                ["sh", str(INSTALL), "--harness", "cli", "--prefix", str(prefix)],
                cwd=REPO,
                env=env,
                capture_output=True,
                text=True,
            )
            source = subprocess.run(
                [
                    "sh",
                    str(INSTALL),
                    "--harness",
                    "cli",
                    "--prefix",
                    str(prefix),
                    "--update",
                    "--from-source",
                ],
                cwd=REPO,
                env=env,
                capture_output=True,
                text=True,
            )
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=5)
        release_text = release.stdout + release.stderr
        self.assertEqual(release.returncode, 0, release_text)
        self.assertIn("dropped features: opportunity-finder", release.stderr)
        self.assertIn("--from-source --features opportunity-finder", release.stderr)
        source_text = source.stdout + source.stderr
        self.assertEqual(source.returncode, 0, source_text)
        logged = cargo_log.read_text() if cargo_log.exists() else ""
        self.assertIn("--features opportunity-finder", logged)
        recorded = (prefix / "bin" / "ensembly-features").read_text()
        self.assertIn("opportunity-finder", recorded)
