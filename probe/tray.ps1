param($mode)
$prof = "$env:RUNNER_TEMP\prof-$mode"
mkdir $prof | Out-Null
node probe/make.js $mode $prof
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = if ($mode -eq 'flag') { '--disable-background-mode' } else { '' }
if (-not ('W.T' -as [type])) { Add-Type -TypeDefinition @'
using System;using System.Text;using System.Collections.Generic;using System.Runtime.InteropServices;
namespace W { public static class T {
delegate bool P(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
public static string All(){var r=new List<string>();EnumWindows((h,l)=>{var s=new StringBuilder(200);GetClassName(h,s,200);if(s.ToString().Contains("Tray")){uint p;GetWindowThreadProcessId(h,out p);r.Add(s+":"+p);}return true;},IntPtr.Zero);return string.Join(" ",r);}
}}
'@ }
Remove-Item 'HKCU:\Control Panel\NotifyIconSettings\*' -Recurse -ErrorAction SilentlyContinue
$p = Start-Process target/debug/lys.exe -ArgumentList '--profile',$prof -PassThru
Start-Sleep 22
$view = @(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Id
Write-Host "ENG $mode view processes: $($view.Count) windows: $([W.T]::All())"
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object { $x = Get-ItemProperty $_.PSPath; Write-Host "ENG $mode icon: $($x.ExecutablePath) | $($x.InitialTooltip)" }
$st = Get-Content "$prof\engine\EBWebView\Local State" -Raw | ConvertFrom-Json
Write-Host "ENG $mode state: $($st.background_mode | ConvertTo-Json -Compress)"
$ex = Get-Content "$prof\engine\EBWebView\Default\Preferences","$prof\engine\EBWebView\Default\Secure Preferences" -Raw -ErrorAction SilentlyContinue
Write-Host "ENG $mode extension loaded: $([bool]($ex -match 'Essai|prof-'))"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = New-Object System.Drawing.Bitmap $b.Width,$b.Height
[System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save("$pwd\shots\$mode.png")
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Start-Sleep 6
Write-Host "ENG $mode view processes after: $(@(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count)"
