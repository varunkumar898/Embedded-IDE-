Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public class VerifyWin32 {
    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
}
"@ -ErrorAction SilentlyContinue

function Query-Window-For-Pid([int]$targetPid) {
    $script:resHwnd = [IntPtr]::Zero
    $script:resTitle = ""
    [VerifyWin32]::EnumWindows({
        param($hwnd, $lparam)
        [uint32]$procId = 0
        [VerifyWin32]::GetWindowThreadProcessId($hwnd, [ref]$procId)
        if ($procId -eq $targetPid -and [VerifyWin32]::IsWindowVisible($hwnd)) {
            $sb = New-Object System.Text.StringBuilder 512
            [VerifyWin32]::GetWindowText($hwnd, $sb, 512) | Out-Null
            $title = $sb.ToString()
            if ($title -like "*Embedded IDE*") {
                $script:resHwnd = $hwnd
                $script:resTitle = $title
                return $false
            }
        }
        return $true
    }, [IntPtr]::Zero)
    return @{ Hwnd = $script:resHwnd; Title = $script:resTitle }
}

# 1. Stop any existing instance
Stop-Process -Name "embedded-ide-app" -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

Write-Host "[1/3] Running start-ide.ps1 in a fresh PowerShell window and letting it return..."
$launcherOutput = & powershell -ExecutionPolicy Bypass -File .\start-ide.ps1 2>&1
$launcherExit = $LASTEXITCODE

Write-Host "Launcher Exit Code: $launcherExit"
Write-Host "Launcher Output:"
$launcherOutput | Out-String | Write-Host

Write-Host "[2/3] Waiting 30 seconds to test survival..."
for ($i = 1; $i -le 6; $i++) {
    Start-Sleep -Seconds 5
    $alive = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue
    $status = if ($alive) { "Alive (PID $($alive.Id))" } else { "NOT RUNNING" }
    Write-Host "  T+$(5 * $i)s: $status"
}

Write-Host "`n[3/3] Inspecting process and window via EnumWindows..."
$proc = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue | Select-Object -First 1

if ($proc) {
    Write-Host "Process found: PID=$($proc.Id), Responding=$($proc.Responding)"
    $winInfo = Query-Window-For-Pid -targetPid $proc.Id
    Write-Host "EnumWindows HWND: $($winInfo.Hwnd)"
    Write-Host "EnumWindows Title: '$($winInfo.Title)'"
    if ($winInfo.Title -eq "Embedded IDE - Workbench (Matte Black)") {
        Write-Host "SUCCESS: Title exactly matches 'Embedded IDE - Workbench (Matte Black)'"
    } else {
        Write-Host "WARNING: Title was '$($winInfo.Title)'"
    }
} else {
    Write-Host "FAIL: Process is not running after 30 seconds."
}
