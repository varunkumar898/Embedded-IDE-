# Remote Build Microservice on Windows ARM64

Embedded IDE supports a containerized remote build backend. This allows developers on Windows on ARM64 to build C/C++ firmware (using `arm-none-eabi-gcc` or `clang`) and embedded Rust firmware (`thumbv7em-none-eabihf`) inside a native ARM64 Linux container without polluting the Windows host environment or installing complex cross-compilers.

---

## 1. Prerequisites

1. **Docker Desktop for Windows** with WSL2 backend enabled.
   - On Windows ARM64, Docker Desktop runs native ARM64 Linux containers with zero emulation overhead.
2. Port `8080` available on `localhost`.

---

## 2. Building and Running the Container

From the repository root:

```powershell
# Build native ARM64 Linux compilation container
docker build -t embedded-ide-arm64-build -f docker/arm64-build/Dockerfile docker/arm64-build/

# Run the container in the background mapped to port 8080
docker run -d --name stm32-builder -p 8080:8080 embedded-ide-arm64-build
```

### Health Check

Verify the build server is responding:

```powershell
curl http://localhost:8080/health
```

Output:
```json
{
  "status": "ready",
  "arch": "aarch64",
  "gcc_version": "arm-none-eabi-gcc (Ubuntu 14.2.0) 14.2.0",
  "rust_version": "rustc 1.85.0 (stable)"
}
```

---

## 3. IDE Configuration

In the IDE:
1. Navigate to **Window -> Preferences -> Build Backend**.
2. Select **Remote HTTP Container**.
3. Set Server URL: `http://localhost:8080`.
4. The IDE automatically computes content hashes across all source files, checking local cache first (`build/remote_cache/<hash>`). If modified, it transmits files to the container and retrieves the compiled `.elf` and diagnostics.

---

## 4. Installed Toolchains in Container

| Tool | Version / Target |
|---|---|
| `arm-none-eabi-gcc` | 14.2.0 (Newlib C / C++) |
| `clang` / `lld` | LLVM 18+ (Cortex-M4 hard-float) |
| `cmake` / `ninja` | CMake 3.28+, Ninja 1.11+ |
| `rustc` | Stable aarch64 host |
| Rust Targets | `thumbv7em-none-eabi`, `thumbv7em-none-eabihf`, `thumbv6m-none-eabi`, `thumbv8m.main-none-eabihf` |
