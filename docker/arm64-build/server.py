#!/usr/bin/env python3
"""
Embedded IDE - Containerized ARM64 Linux Compilation Microservice
Target: linux/arm64 container running on Windows on ARM Docker Desktop
"""

import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import base64
import re
from typing import Dict, Any, List

# Token MUST be provided via environment variable BUILD_SERVER_TOKEN.
# No default secret exists.
AUTH_TOKEN = os.environ.get("BUILD_SERVER_TOKEN")
MAX_TIMEOUT_SECONDS = int(os.environ.get("BUILD_TIMEOUT_SECONDS", "120"))
PORT = int(os.environ.get("BUILD_SERVER_PORT", "8080"))

class BuildServerHandler(http.server.BaseHTTPRequestHandler):
    def _send_json(self, status_code: int, data: Dict[str, Any]):
        response_bytes = json.dumps(data).encode("utf-8")
        self.send_response(status_code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(response_bytes)))
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.end_headers()
        self.wfile.write(response_bytes)

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.end_headers()

    def _check_auth(self) -> bool:
        if not AUTH_TOKEN:
            # If server administrator did not configure BUILD_SERVER_TOKEN, reject all builds
            return False
        auth_header = self.headers.get("Authorization", "").strip()
        expected = f"Bearer {AUTH_TOKEN}".strip()
        return auth_header == expected

    def do_GET(self):
        if self.path in ("/health", "/api/v1/health"):
            status = {
                "status": "ready",
                "arch": "aarch64",
                "auth_configured": bool(AUTH_TOKEN),
                "gcc_version": subprocess.getoutput("arm-none-eabi-gcc --version").split("\n")[0] if shutil.which("arm-none-eabi-gcc") else "not installed",
                "rust_version": subprocess.getoutput("rustc --version") if shutil.which("rustc") else "not installed",
                "cmake_version": subprocess.getoutput("cmake --version").split("\n")[0] if shutil.which("cmake") else "not installed",
            }
            self._send_json(200, status)
        else:
            self._send_json(404, {"error": "Not Found"})

    def do_POST(self):
        if self.path not in ("/api/v1/build", "/build"):
            self._send_json(404, {"error": "Endpoint not found. Use POST /api/v1/build"})
            return

        if not self._check_auth():
            self._send_json(401, {"error": "Unauthorized. Provide valid Bearer token in Authorization header."})
            return

        content_length = int(self.headers.get("Content-Length", 0))
        if content_length <= 0:
            self._send_json(400, {"error": "Empty request body"})
            return

        try:
            body = self.rfile.read(content_length).decode("utf-8")
            payload = json.loads(body)
        except Exception as e:
            self._send_json(400, {"error": f"Invalid JSON payload: {e}"})
            return

        manifest = payload.get("manifest", {})
        files = payload.get("files", {})

        result = self._execute_build(manifest, files)
        status_code = 200 if result.get("success", False) else 422
        self._send_json(status_code, result)

    def _execute_build(self, manifest: Dict[str, Any], files: Dict[str, str]) -> Dict[str, Any]:
        source_hash = manifest.get("source_hash", "")
        project_name = manifest.get("project_name", "firmware")
        language = manifest.get("language", "c").lower()
        build_system = manifest.get("build_system", "cmake").lower()
        target_mcu = manifest.get("target_mcu", "STM32F401RE")
        build_type = manifest.get("build_type", "Debug")

        temp_dir = tempfile.mkdtemp(prefix="emb_build_")
        logs: List[Dict[str, str]] = []
        diagnostics: List[Dict[str, Any]] = []

        try:
            # 1. Unpack files
            for rel_path, content in files.items():
                dest_path = os.path.join(temp_dir, rel_path)
                os.makedirs(os.path.dirname(dest_path), exist_ok=True)
                # Content may be text or base64
                with open(dest_path, "w", encoding="utf-8") as f:
                    f.write(content)

            logs.append({"kind": "Info", "message": f"Compilation started for {project_name} [{language}] (Target: {target_mcu})"})
            start_time = time.time()

            # 2. Compile
            if language == "rust" or "Cargo.toml" in files or build_system == "cargo":
                success, exit_code = self._build_rust(temp_dir, manifest, logs, diagnostics)
            elif build_system in ("cmake", "ninja") or "CMakeLists.txt" in files:
                success, exit_code = self._build_cmake(temp_dir, manifest, logs, diagnostics)
            elif "Makefile" in files or build_system == "makefile":
                success, exit_code = self._build_make(temp_dir, manifest, logs, diagnostics)
            else:
                success, exit_code = self._build_direct_gcc(temp_dir, manifest, logs, diagnostics)

            elapsed = time.time() - start_time
            logs.append({"kind": "Info", "message": f"Compilation finished in {elapsed:.2f}s with exit code {exit_code}."})

            # 3. Locate output artifact and map
            artifact_bytes = b""
            artifact_name = ""
            bin_bytes = b""
            hex_bytes = b""
            map_content = ""
            size_report = {}

            if success:
                artifact_path, name = self._find_artifact(temp_dir, project_name)
                if artifact_path and os.path.exists(artifact_path):
                    artifact_name = name
                    with open(artifact_path, "rb") as af:
                        artifact_bytes = af.read()
                    size_report = self._compute_size_report(artifact_path)
                    logs.append({"kind": "Info", "message": f"Generated artifact: {artifact_name} ({len(artifact_bytes)} bytes)"})

                    # If artifact is an ELF, generate .bin and .hex using objcopy
                    if artifact_path.endswith(".elf") and shutil.which("arm-none-eabi-objcopy"):
                        base_path = os.path.splitext(artifact_path)[0]
                        bin_path = base_path + ".bin"
                        hex_path = base_path + ".hex"
                        subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", artifact_path, bin_path], cwd=temp_dir)
                        subprocess.run(["arm-none-eabi-objcopy", "-O", "ihex", artifact_path, hex_path], cwd=temp_dir)
                        if os.path.exists(bin_path):
                            with open(bin_path, "rb") as bf:
                                bin_bytes = bf.read()
                            logs.append({"kind": "Info", "message": f"Generated binary artifact: {os.path.basename(bin_path)} ({len(bin_bytes)} bytes)"})
                        if os.path.exists(hex_path):
                            with open(hex_path, "rb") as hf:
                                hex_bytes = hf.read()

                map_path = self._find_map_file(temp_dir)
                if map_path and os.path.exists(map_path):
                    with open(map_path, "r", encoding="utf-8", errors="ignore") as mf:
                        map_content = mf.read()

            return {
                "success": success,
                "exit_code": exit_code,
                "source_hash": source_hash,
                "project_name": project_name,
                "logs": logs,
                "diagnostics": diagnostics,
                "artifact_name": artifact_name,
                "artifact_base64": base64.b64encode(artifact_bytes).decode("ascii") if artifact_bytes else "",
                "bin_base64": base64.b64encode(bin_bytes).decode("ascii") if bin_bytes else "",
                "hex_base64": base64.b64encode(hex_bytes).decode("ascii") if hex_bytes else "",
                "artifact_size_bytes": len(artifact_bytes),
                "size_report": size_report,
                "map_report_content": map_content,
                "elapsed_seconds": elapsed,
            }

        finally:
            shutil.rmtree(temp_dir, ignore_errors=True)

    def _build_cmake(self, cwd: str, manifest: Dict[str, Any], logs: List[Dict[str, str]], diagnostics: List[Dict[str, Any]]):
        build_dir = os.path.join(cwd, "build")
        os.makedirs(build_dir, exist_ok=True)
        build_type = manifest.get("build_type", "Debug")

        cmd_config = ["cmake", "-B", build_dir, "-S", cwd, f"-DCMAKE_BUILD_TYPE={build_type}", "-GNinja"]
        res_cfg = subprocess.run(cmd_config, cwd=cwd, capture_output=True, text=True, timeout=MAX_TIMEOUT_SECONDS)
        for line in res_cfg.stdout.splitlines():
            logs.append({"kind": "Info", "message": line})
        for line in res_cfg.stderr.splitlines():
            logs.append({"kind": "Warning", "message": line})

        if res_cfg.returncode != 0:
            self._parse_diagnostics(res_cfg.stderr, diagnostics)
            return False, res_cfg.returncode

        cmd_build = ["cmake", "--build", build_dir]
        res_bld = subprocess.run(cmd_build, cwd=cwd, capture_output=True, text=True, timeout=MAX_TIMEOUT_SECONDS)
        for line in res_bld.stdout.splitlines():
            logs.append({"kind": "Info", "message": line})
        for line in res_bld.stderr.splitlines():
            logs.append({"kind": "Warning", "message": line})

        self._parse_diagnostics(res_bld.stderr + "\n" + res_bld.stdout, diagnostics)
        return (res_bld.returncode == 0), res_bld.returncode

    def _build_make(self, cwd: str, manifest: Dict[str, Any], logs: List[Dict[str, str]], diagnostics: List[Dict[str, Any]]):
        cmd = ["make", "-j4"]
        res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=MAX_TIMEOUT_SECONDS)
        for line in res.stdout.splitlines():
            logs.append({"kind": "Info", "message": line})
        for line in res.stderr.splitlines():
            logs.append({"kind": "Warning", "message": line})
        self._parse_diagnostics(res.stderr + "\n" + res.stdout, diagnostics)
        return (res.returncode == 0), res.returncode

    def _build_rust(self, cwd: str, manifest: Dict[str, Any], logs: List[Dict[str, str]], diagnostics: List[Dict[str, Any]]):
        target = manifest.get("target_triple", "thumbv7em-none-eabihf")
        cmd = ["cargo", "build", f"--target={target}"]
        if manifest.get("build_type", "Debug").lower() == "release":
            cmd.append("--release")

        res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=MAX_TIMEOUT_SECONDS)
        for line in res.stdout.splitlines():
            logs.append({"kind": "Info", "message": line})
        for line in res.stderr.splitlines():
            logs.append({"kind": "Warning", "message": line})
        self._parse_diagnostics(res.stderr + "\n" + res.stdout, diagnostics)
        return (res.returncode == 0), res.returncode

    def _build_direct_gcc(self, cwd: str, manifest: Dict[str, Any], logs: List[Dict[str, str]], diagnostics: List[Dict[str, Any]]):
        c_files = []
        for root, _, fs in os.walk(cwd):
            for f in fs:
                if f.endswith((".c", ".s", ".S")):
                    c_files.append(os.path.join(root, f))

        if not c_files:
            logs.append({"kind": "Error", "message": "No C source files or recognized build descriptor found."})
            return False, 1

        out_elf = os.path.join(cwd, f"{manifest.get('project_name', 'firmware')}.elf")

        # Derive target architecture flags from manifest
        target_triple = manifest.get("target_triple", "").lower()
        target_mcu = manifest.get("target_mcu", "").lower()
        if "thumbv7m" in target_triple or "m3" in target_mcu or "f103" in target_mcu:
            arch_flags = ["-mcpu=cortex-m3", "-mthumb", "-mfloat-abi=soft"]
        elif "thumbv6m" in target_triple or "m0" in target_mcu:
            arch_flags = ["-mcpu=cortex-m0", "-mthumb", "-mfloat-abi=soft"]
        elif "thumbv8m" in target_triple or "m33" in target_mcu:
            arch_flags = ["-mcpu=cortex-m33", "-mthumb", "-mfloat-abi=hard", "-mfpu=fpv5-sp-d16"]
        else:
            arch_flags = ["-mcpu=cortex-m4", "-mthumb", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16"]

        # Check for linker script (*.ld)
        ld_flags = []
        for root, _, fs in os.walk(cwd):
            for f in fs:
                if f.endswith(".ld"):
                    ld_flags.extend(["-T", os.path.join(root, f)])
                    break

        map_file = os.path.join(cwd, f"{manifest.get('project_name', 'firmware')}.map")
        ld_flags.append(f"-Wl,-Map={map_file}")
        ld_flags.append("-Wl,--gc-sections")

        cmd = [
            "arm-none-eabi-gcc",
            *arch_flags,
            "-O2",
            "-Wall",
            "-specs=nano.specs",
            "-u", "_printf_float",
            "-lm",
            "-o", out_elf
        ] + ld_flags + c_files

        res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=MAX_TIMEOUT_SECONDS)
        for line in res.stdout.splitlines():
            logs.append({"kind": "Info", "message": line})
        for line in res.stderr.splitlines():
            logs.append({"kind": "Warning", "message": line})
        self._parse_diagnostics(res.stderr, diagnostics)
        return (res.returncode == 0), res.returncode

    def _parse_diagnostics(self, output: str, diagnostics: List[Dict[str, Any]]):
        re_diag = re.compile(r"^(.*?):(\d+):(\d+):\s+(error|warning|note):\s+(.*?)(?:\s+\[(.*?)\])?$")
        for line in output.splitlines():
            m = re_diag.match(line.strip())
            if m:
                severity = m.group(4).capitalize()
                diagnostics.append({
                    "file": os.path.basename(m.group(1)),
                    "line": int(m.group(2)),
                    "column": int(m.group(3)),
                    "severity": severity,
                    "message": m.group(5),
                    "rule": m.group(6)
                })

    def _find_artifact(self, cwd: str, project_name: str):
        candidates = []
        for root, _, files in os.walk(cwd):
            for f in files:
                if f.endswith((".elf", ".bin", ".hex", ".uf2")):
                    candidates.append(os.path.join(root, f))

        for c in candidates:
            if c.endswith(".elf"):
                return c, os.path.basename(c)
        if candidates:
            return candidates[0], os.path.basename(candidates[0])
        return None, ""

    def _find_map_file(self, cwd: str):
        for root, _, files in os.walk(cwd):
            for f in files:
                if f.endswith(".map"):
                    return os.path.join(root, f)
        return None

    def _compute_size_report(self, elf_path: str) -> Dict[str, int]:
        try:
            res = subprocess.run(["arm-none-eabi-size", elf_path], capture_output=True, text=True, timeout=5)
            lines = res.stdout.strip().splitlines()
            if len(lines) >= 2:
                parts = lines[1].split()
                if len(parts) >= 3:
                    text = int(parts[0])
                    data = int(parts[1])
                    bss = int(parts[2])
                    return {
                        "text": text,
                        "data": data,
                        "bss": bss,
                        "total_flash": text + data,
                        "total_ram": data + bss
                    }
        except Exception:
            pass
        return {}

def run_server():
    if not AUTH_TOKEN:
        print("[WARNING] BUILD_SERVER_TOKEN environment variable is NOT set.")
        print("[SECURITY] Remote builds will be rejected until a token is set via environment variable.")

    server_address = ("", PORT)
    httpd = http.server.ThreadingHTTPServer(server_address, BuildServerHandler)
    print(f"[Remote Build Server] Listening on port {PORT} (linux/arm64)...")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("\n[Remote Build Server] Shutting down.")
        httpd.server_close()

if __name__ == "__main__":
    run_server()
