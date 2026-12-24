param($k, $then)
Add-Type -AssemblyName System.Windows.Forms
$w = New-Object -ComObject WScript.Shell
$p = Get-Process lys | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
$ok = $w.AppActivate($p.Id)
Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait($k)
if ($then) { Start-Sleep -Milliseconds 1200; [System.Windows.Forms.SendKeys]::SendWait($then) }
"$ok $($p.MainWindowTitle)"
