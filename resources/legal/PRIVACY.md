# Embedded IDE Privacy and Data Handling Notice

**Document Version:** 1.0.0  
**Effective Date:** YYYY-MM-DD  

> [!WARNING]
> **LEGAL NOTICE & DISCLAIMER:**  
> This notice is a working technical disclosure of application data storage and networking behavior. It is **not legally final** and does not constitute formal legal counsel. A qualified privacy attorney must review this document prior to commercial release. `[LEGAL REVIEW]`

---

## 1. Principles and Scope
Embedded IDE operates on a **local-first, privacy-by-default** model. The Software does not harvest personal identity data, does not transmit telemetry to external cloud servers, and confines compilation requests to local machine boundaries. `[LEGAL REVIEW]`

---

## 2. Local Data Storage on Host Machine

The Software stores operational state strictly within local machine directories:

### 2.1 Hardware Session Logs
* **Location:** `<WorkspaceRoot>/logs/session_YYYYMMDDTHHMMSS.log`
* **Contents:** Timestamps, probe enumeration results, WinUSB connection events, SWD target identification (`DBGMCU_IDCODE`), flash programming progress, and serial connect/disconnect events.
* **Security:** Hardware logs do not store user identity or source code text. Build server authentication tokens are sanitized and masked as `emb_sec_****`.

### 2.2 Single-Instance Coordination Lock
* **Location:** `%LOCALAPPDATA%\EmbeddedIDE\embedded-ide.lock`
* **Contents:** Operating system process ID (PID), process start timestamp, Win32 window handle, and application executable path.
* **Retention:** Automatically removed upon application exit or recovery.

### 2.3 Terms Acceptance Record
* **Location:** `%LOCALAPPDATA%\EmbeddedIDE\acceptance.json`
* **Contents:** EULA version string, third-party notices version string, acceptance timestamp in UTC ISO-8601, and the SHA-256 cryptographic digest of the accepted EULA text.
* **Privacy:** Contains **no** username, computer hostname, MAC address, IP address, or identifying device serials.

### 2.4 User Project Files
* **Location:** User-specified project workspaces.
* **Contents:** Source code files (`.c`, `.rs`, `.s`), build manifests (`.ide.toml`, `Cargo.toml`, `CMakeLists.txt`), and generated binaries (`.elf`, `.bin`). Stored entirely within user-managed file locations.

---

## 3. Network and Inter-Process Communications

### 3.1 Local Build Server Communication
* **Endpoint:** `http://127.0.0.1:8080/` (WSL2 Linux container loopback).
* **Data Transmitted:** Project build archives dispatched over HTTP loopback to the WSL2 container for containerized compilation.
* **Authentication:** A cryptographically random session token passed via standard `Authorization: Bearer` headers. All transmissions occur strictly within localhost/loopback boundaries.
* **External Transmissions:** No compilation data, source code, or telemetry is dispatched over public internet routes. `[LEGAL REVIEW]`

### 3.2 Telemetry and Diagnostics
* The Software contains **no telemetry collectors, user analytics SDKs, advertising modules, or background cloud sync services**. `[LEGAL REVIEW]`

---

## 4. User Control and Data Deletion
Users may delete stored data at any time:
1. Deleting `%LOCALAPPDATA%\EmbeddedIDE\acceptance.json` resets the terms acceptance record (triggering the review screen on the next launch).
2. Deleting `<WorkspaceRoot>/logs/` clears all historical diagnostic logs.
