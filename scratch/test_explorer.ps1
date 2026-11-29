$exe = "C:\Users\varun\Desktop\Embedded IDE\target\release\embedded-ide-app.exe"
Write-Host "Launching via explorer.exe..."
Start-Process -FilePath "explorer.exe" -ArgumentList "`"$exe`""
Start-Sleep -Seconds 3

$p = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue | Select-Object -First 1
Write-Host "Process running: $($p -ne $null)"
if ($p) {
    Write-Host "PID: $($p.Id)"
    Write-Host "MainWindowHandle: $($p.MainWindowHandle)"
}
