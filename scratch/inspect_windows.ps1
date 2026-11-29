Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public class Win32Inspector {
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }
}
"@

$p = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) {
    Write-Host "No embedded-ide-app process found."
    exit
}

Write-Host "Process ID: $($p.Id)"
Write-Host "Process.MainWindowHandle: $($p.MainWindowHandle)"

$windows = New-Object System.Collections.Generic.List[IntPtr]

[Win32Inspector]::EnumWindows({
    param($hwnd, $lparam)
    [uint32]$procId = 0
    [Win32Inspector]::GetWindowThreadProcessId($hwnd, [ref]$procId)
    if ($procId -eq $p.Id) {
        $windows.Add($hwnd)
    }
    return $true
}, [IntPtr]::Zero)

Write-Host "Found $($windows.Count) windows for process $($p.Id):"

foreach ($hwnd in $windows) {
    $sb = New-Object System.Text.StringBuilder 512
    [Win32Inspector]::GetWindowText($hwnd, $sb, 512) | Out-Null
    $title = $sb.ToString()
    $visible = [Win32Inspector]::IsWindowVisible($hwnd)
    $rect = New-Object Win32Inspector+RECT
    [Win32Inspector]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top

    Write-Host "HWND: $hwnd | Title: '$title' | Visible: $visible | Rect: [$($rect.Left), $($rect.Top), $($rect.Right), $($rect.Bottom)] (${width}x${height})"
}
