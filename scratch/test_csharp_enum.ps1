Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public class RealWin32Inspector {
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

    public static List<IntPtr> GetWindowsForPid(int pid) {
        List<IntPtr> results = new List<IntPtr>();
        EnumWindows((hwnd, lParam) => {
            uint procId;
            GetWindowThreadProcessId(hwnd, out procId);
            if (procId == pid) {
                results.Add(hwnd);
            }
            return true;
        }, IntPtr.Zero);
        return results;
    }
}
"@

$p = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) {
    Write-Host "No process found."
    exit
}

Write-Host "Process ID: $($p.Id)"
$hwnds = [RealWin32Inspector]::GetWindowsForPid($p.Id)
Write-Host "Found $($hwnds.Count) windows:"

foreach ($hwnd in $hwnds) {
    $sb = New-Object System.Text.StringBuilder 512
    [RealWin32Inspector]::GetWindowText($hwnd, $sb, 512) | Out-Null
    $title = $sb.ToString()
    $visible = [RealWin32Inspector]::IsWindowVisible($hwnd)
    $rect = New-Object RealWin32Inspector+RECT
    [RealWin32Inspector]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top

    Write-Host "HWND: $hwnd | Title: '$title' | Visible: $visible | Rect: [$($rect.Left), $($rect.Top), $($rect.Right), $($rect.Bottom)] (${width}x${height})"
}
