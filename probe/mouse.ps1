param([int]$x, [int]$y, [int]$click, [string]$k)
Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f,int x,int y,uint d,IntPtr e);'
[W.U]::SetProcessDPIAware() | Out-Null
[W.U]::SetCursorPos($x, $y) | Out-Null
foreach ($i in 1..4) { [W.U]::mouse_event(1, (($i % 2) * 2 - 1), 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 120 }
if ($click) { [W.U]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60; [W.U]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero) }
if ($k) { Start-Sleep -Milliseconds 1000; Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait($k) }
