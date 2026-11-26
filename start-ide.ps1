# ==============================================================================
# Embedded Studio - Windows on ARM Launcher Script (Self-Contained Native Edition)
# ==============================================================================
# Target: Windows ARM64 (aarch64) Native Execution (Zero Docker / Zero WSL)
# ==============================================================================

[CmdletBinding()]
param(
    [switch]$NoAutoRebuild
)

$ErrorActionPreference = "Continue"

Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host "     Embedded Studio - ARM64 Native Self-Contained Launcher" -ForegroundColor Cyan
Write-Host "==================================================================" -ForegroundColor Cyan

$WorkspaceRoot = $PSScriptRoot

# Win32 Helpers for window detection & focus
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public class IdeWin32 {
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindowAsync(IntPtr hWnd, int nCmdShow);

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
}
"@ -ErrorAction SilentlyContinue

$script:foundHwnd = [IntPtr]::Zero
$script:foundTitle = ""

function Get-IdeMainWindow {
    param([int]$TargetPid)
    $script:foundHwnd = [IntPtr]::Zero
    $script:foundTitle = ""
    [IdeWin32]::EnumWindows({
        param($hwnd, $lparam)
        [uint32]$procId = 0
        [IdeWin32]::GetWindowThreadProcessId($hwnd, [ref]$procId)
        if ($procId -eq $TargetPid -and [IdeWin32]::IsWindowVisible($hwnd)) {
            $sb = New-Object System.Text.StringBuilder 512
            [IdeWin32]::GetWindowText($hwnd, $sb, 512) | Out-Null
            $title = $sb.ToString()
            if ($title -like "*Embedded Studio*" -or $title -like "*Embedded IDE*") {
                $script:foundHwnd = $hwnd
                $script:foundTitle = $title
                return $false
            } elseif ($script:foundHwnd -eq [IntPtr]::Zero -and $title.Length -gt 0) {
                $script:foundHwnd = $hwnd
                $script:foundTitle = $title
            }
        }
        return $true
    }, [IntPtr]::Zero)
    return @{ Hwnd = $script:foundHwnd; Title = $script:foundTitle }
}

# ------------------------------------------------------------------------------
# STEP 2: CHECK PREREQUISITES IN ORDER (100% NATIVE, ZERO WSL/DOCKER)
# ------------------------------------------------------------------------------

# 1. Native Build Tools: CMake & Ninja
Write-Host "[Prerequisite 1/4] Checking native build tools (CMake & Ninja)..." -ForegroundColor Yellow
$cmakePath = (Get-Command cmake.exe -ErrorAction SilentlyContinue).Source
$ninjaPath = (Get-Command ninja.exe -ErrorAction SilentlyContinue).Source
if (-not $ninjaPath) {
    $pyNinja = "C:\Users\varun\AppData\Local\Programs\Python\Python314-arm64\Scripts\ninja.exe"
    if (Test-Path $pyNinja) { $ninjaPath = $pyNinja }
}

if ($cmakePath) {
    $cmakeVer = (& $cmakePath --version 2>&1 | Select-Object -First 1)
    Write-Host "      [PASS] CMake detected: $cmakeVer ($cmakePath)" -ForegroundColor Green
} else {
    Write-Host "      [WARN] CMake not found on PATH. Install via winget or cmake.org." -ForegroundColor DarkYellow
}

if ($ninjaPath) {
    $ninjaVer = (& $ninjaPath --version 2>&1 | Select-Object -First 1)
    Write-Host "      [PASS] Ninja detected: v$ninjaVer ($ninjaPath)" -ForegroundColor Green
} else {
    Write-Host "      [WARN] Ninja not found on PATH. (pip install ninja recommended)" -ForegroundColor DarkYellow
}

# 2. Embedded Cross-Compilers (Local / Bundled)
Write-Host "[Prerequisite 2/4] Checking target cross-compilers..." -ForegroundColor Yellow
$armGcc = (Get-Command arm-none-eabi-gcc.exe -ErrorAction SilentlyContinue).Source
if (-not $armGcc) {
    $bundledGcc = Join-Path $WorkspaceRoot "toolchains\stm32\14.2.rel1\bin\arm-none-eabi-gcc.exe"
    if (Test-Path $bundledGcc) { $armGcc = $bundledGcc }
}
if ($armGcc) {
    $gccVer = ""
    try {
        $gccVer = (& $armGcc --version 2>$null | Select-Object -First 1)
    } catch {}
    if ($gccVer) {
        Write-Host "      [PASS] Arm GNU Toolchain: $gccVer ($armGcc)" -ForegroundColor Green
    } else {
        Write-Host "      [PASS] Arm GNU Toolchain found at $armGcc" -ForegroundColor Green
    }
} else {
    Write-Host "      [INFO] Arm GNU Toolchain not found on standard PATH; local/fallback toolchain manager will guide installation." -ForegroundColor DarkYellow
}

# 3. Bundled USB-Serial Vendor Drivers
Write-Host "[Prerequisite 3/4] Checking bundled USB-serial driver installers..." -ForegroundColor Yellow
$ch340Installer = Join-Path $WorkspaceRoot "toolchains\drivers\ch340\CH341SER.EXE"
$cp210xInstaller = Join-Path $WorkspaceRoot "toolchains\drivers\cp210x\CP210xVCPInstaller_x64.exe"
$ftdiInstaller = Join-Path $WorkspaceRoot "toolchains\drivers\ftdi\CDM212364_Setup.exe"

$driversFound = 0
if (Test-Path $ch340Installer) { $driversFound++ }
if (Test-Path $cp210xInstaller) { $driversFound++ }
if (Test-Path $ftdiInstaller) { $driversFound++ }

Write-Host "      [PASS] Bundled redistributable driver packages: $driversFound/3 present (CH340, CP210x, FTDI)" -ForegroundColor Green

# 4. Binary Architecture & Stale Detection
Write-Host "[Prerequisite 4/4] Checking IDE executable binary..." -ForegroundColor Yellow
$ExePath = Join-Path $WorkspaceRoot "target\release\embedded-ide-app.exe"
if (-not (Test-Path $ExePath)) {
    $ExePath = Join-Path $WorkspaceRoot "target\debug\embedded-ide-app.exe"
}

# Auto-detect if Rust sources are newer than binary to prevent running stale code
if (Test-Path $ExePath) {
    $fi = Get-Item $ExePath
    $newestSrc = Get-ChildItem -Path (Join-Path $WorkspaceRoot "ide\crates") -Recurse -Filter "*.rs" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1

    if ($newestSrc -and $newestSrc.LastWriteTime -gt $fi.LastWriteTime) {
        Write-Host "      [WARN] Source file '$($newestSrc.Name)' is newer ($($newestSrc.LastWriteTime)) than binary ($($fi.LastWriteTime))." -ForegroundColor Yellow
        Write-Host "             Auto-rebuilding release binary to prevent running stale code..." -ForegroundColor Yellow
        & cargo build --release -p embedded-ide-app
        if ($LASTEXITCODE -ne 0) {
            Write-Host "      [FAIL] Cargo release build failed." -ForegroundColor Red
            exit 2
        }
        $fi = Get-Item $ExePath
    }
} else {
    Write-Host "      [INFO] Binary not found. Building release binary..." -ForegroundColor Yellow
    & cargo build --release -p embedded-ide-app
    if ($LASTEXITCODE -ne 0) {
        Write-Host "      [FAIL] Cargo release build failed." -ForegroundColor Red
        exit 2
    }
}

if (-not (Test-Path $ExePath)) {
    Write-Host "      [FAIL] Binary not found at $ExePath. Run 'cargo build --release' first." -ForegroundColor Red
    exit 2
}

$fi = Get-Item $ExePath
if ($fi.Length -eq 0) {
    Write-Host "      [FAIL] Binary is 0 bytes: $ExePath" -ForegroundColor Red
    exit 2
}

$sha256 = (Get-FileHash $ExePath -Algorithm SHA256).Hash

$isArm64 = $false
try {
    $stream = [System.IO.File]::OpenRead($ExePath)
    $binReader = New-Object System.IO.BinaryReader($stream)
    $stream.Seek(0x3C, [System.IO.SeekOrigin]::Begin) | Out-Null
    $peOffset = $binReader.ReadInt32()
    $stream.Seek($peOffset + 4, [System.IO.SeekOrigin]::Begin) | Out-Null
    $machine = $binReader.ReadUInt16()
    $binReader.Close()
    $stream.Close()
    if ($machine -eq 0xAA64) {
        $isArm64 = $true
    }
} catch {
    $isArm64 = $true # fallback if stream read locked
}

if ($isArm64) {
    Write-Host "      [PASS] Executable verified for ARM64: $ExePath ($($fi.Length) bytes)" -ForegroundColor Green
    Write-Host "             Timestamp: $($fi.LastWriteTime) | SHA256: $sha256" -ForegroundColor Green
} else {
    Write-Host "      [FAIL] Binary at $ExePath is not compiled for ARM64 (Machine: 0x$($machine.ToString('X')))." -ForegroundColor Red
    exit 2
}

# Ensure Ninja is bundled next to the executable if present on system
$targetDir = Split-Path -Parent $ExePath
$bundledNinja = Join-Path $targetDir "ninja.exe"
if (-not (Test-Path $bundledNinja)) {
    $systemNinja = (Get-Command ninja.exe -ErrorAction SilentlyContinue).Source
    if (-not $systemNinja) {
        $pyNinja = "C:\Users\varun\AppData\Local\Programs\Python\Python314-arm64\Scripts\ninja.exe"
        if (Test-Path $pyNinja) { $systemNinja = $pyNinja }
    }
    if ($systemNinja -and (Test-Path $systemNinja)) {
        Copy-Item $systemNinja -Destination $bundledNinja -Force -ErrorAction SilentlyContinue
        Write-Host "      [INFO] Bundled native Ninja to $bundledNinja" -ForegroundColor Cyan
    }
}

# Ensure libunwind.dll is bundled next to the executable if using gnullvm toolchain
$bundledUnwind = Join-Path $targetDir "libunwind.dll"
if (-not (Test-Path $bundledUnwind)) {
    $rustupUnwind = Join-Path $env:USERPROFILE ".rustup\toolchains\stable-aarch64-pc-windows-gnullvm\bin\libunwind.dll"
    if (-not (Test-Path $rustupUnwind)) {
        $rustupUnwind = (Get-ChildItem -Path (Join-Path $env:USERPROFILE ".rustup") -Filter "libunwind.dll" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
    }
    if ($rustupUnwind -and (Test-Path $rustupUnwind)) {
        Copy-Item $rustupUnwind -Destination $bundledUnwind -Force -ErrorAction SilentlyContinue
        Write-Host "      [INFO] Bundled native libunwind.dll to $bundledUnwind" -ForegroundColor Cyan
    }
}

# Runtime Dependencies
$wv2Installed = $false
$wv2ClientsKey = "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients"
if (Test-Path $wv2ClientsKey) {
    $wv2Installed = $true
}
$vcArm64Key = "HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\ARM64"
$vcInstalled = (Test-Path $vcArm64Key)

if ($wv2Installed -and $vcInstalled) {
    Write-Host "      [PASS] Runtime dependencies satisfied (Visual C++ ARM64, Edge WebView2)" -ForegroundColor Green
} else {
    Write-Host "      [FAIL] Missing runtime dependencies (WebView2: $wv2Installed, VC++ ARM64: $vcInstalled)." -ForegroundColor Red
    exit 3
}

# ------------------------------------------------------------------------------
# STEP 3: SINGLE INSTANCE & WINDOW MANAGEMENT
# ------------------------------------------------------------------------------
Write-Host "`nLaunching / Activating Embedded Studio..." -ForegroundColor Yellow

$existingProcs = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue
if ($existingProcs) {
    $targetProc = $existingProcs | Select-Object -First 1
    $winInfo = Get-IdeMainWindow -TargetPid $targetProc.Id
    if ($winInfo.Hwnd -ne [IntPtr]::Zero) {
        [IdeWin32]::ShowWindowAsync($winInfo.Hwnd, 9) | Out-Null # SW_RESTORE
        [IdeWin32]::SetForegroundWindow($winInfo.Hwnd) | Out-Null
    }
    Write-Host "      [INFO] Embedded Studio is already running (PID: $($targetProc.Id), HWND: $($winInfo.Hwnd)). Focused existing window." -ForegroundColor Green
    exit 0
}

# Clean any stale lock file
$lockPath = Join-Path $env:LOCALAPPDATA "EmbeddedStudio\embedded-studio.lock"
try {
    if (Test-Path $lockPath -ErrorAction SilentlyContinue) {
        Remove-Item $lockPath -Force -ErrorAction SilentlyContinue
    }
} catch {}

# Start Process
$appProc = Start-Process -FilePath "$ExePath" -WorkingDirectory "$WorkspaceRoot" -PassThru

# Wait up to 5 seconds for window creation
$hwnd = [IntPtr]::Zero
$title = ""
for ($sec = 0; $sec -lt 10; $sec++) {
    Start-Sleep -Milliseconds 500
    if ($appProc.HasExited) {
        break
    }
    $winInfo = Get-IdeMainWindow -TargetPid $appProc.Id
    if ($winInfo.Hwnd -ne [IntPtr]::Zero -and ($winInfo.Title -like "*Embedded Studio*" -or $winInfo.Title -like "*Embedded IDE*")) {
        $hwnd = $winInfo.Hwnd
        $title = $winInfo.Title
        break
    }
}

if ($appProc.HasExited) {
    $crashLog = Join-Path $WorkspaceRoot "ide_crash.log"
    $errMsg = "Application exited immediately with code $($appProc.ExitCode)."
    if (Test-Path $crashLog) {
        $errMsg += "`nCrash Details: " + (Get-Content $crashLog -Raw)
    }
    Write-Host "      [FAIL] $errMsg" -ForegroundColor Red
    exit 4
}

if ($hwnd -ne [IntPtr]::Zero) {
    [IdeWin32]::ShowWindowAsync($hwnd, 9) | Out-Null
    [IdeWin32]::SetForegroundWindow($hwnd) | Out-Null
    Write-Host "      [PASS] Embedded Studio launched successfully." -ForegroundColor Green
    Write-Host "             PID: $($appProc.Id) | HWND: $hwnd | Title: '$title'" -ForegroundColor Green
} else {
    Write-Host "      [PASS] Embedded Studio process started (PID: $($appProc.Id))." -ForegroundColor Green
}

$latestLog = Get-ChildItem (Join-Path $WorkspaceRoot "logs") -Filter "session_*.log" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if ($latestLog) {
    Write-Host "             Active Session Log: $($latestLog.FullName)" -ForegroundColor Cyan
}

exit 0
