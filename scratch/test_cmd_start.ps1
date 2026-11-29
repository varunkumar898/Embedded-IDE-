$exe = "C:\Users\varun\Desktop\Embedded IDE\target\release\embedded-ide-app.exe"
$cmd = "cmd.exe /c start `"`" `"$exe`""
Write-Host "Running: $cmd"
cmd.exe /c start "" "$exe"
Start-Sleep -Seconds 2
$p = Get-Process -Name "embedded-ide-app" -ErrorAction SilentlyContinue | Select-Object -First 1
Write-Host "Process running: $($p -ne $null), PID=$($p.Id)"
