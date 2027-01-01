param([string]$Exe, [string]$Label, [string]$Window, [string]$Plugins = "()", [string]$More = "", [int]$Seconds = 20)
Add-Type -Namespace Native -Name Shown -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool IsHungAppWindow(System.IntPtr window); [DllImport("user32.dll")] public static extern bool IsZoomed(System.IntPtr window); [DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr window, int[] area); [DllImport("user32.dll")] public static extern System.IntPtr GetDC(System.IntPtr window); [DllImport("gdi32.dll")] public static extern uint GetPixel(System.IntPtr canvas, int x, int y);'
[Native.Shown]::SetProcessDPIAware() | Out-Null
$folder = "$env:APPDATA/tubefast/data"
Remove-Item "$env:APPDATA/tubefast" -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $folder | Out-Null
"{`"window`": `"$Window`", `"app`": `"(style:1,plugins:$Plugins$More)`"}" | Set-Content "$folder/app.ron" -Encoding utf8NoBOM
$app = Start-Process $Exe -PassThru
$stuck = 0
foreach ($second in 1..$Seconds) {
  Start-Sleep 1
  $app.Refresh()
  if ($app.HasExited) { "$Label CLOSED with $($app.ExitCode) after $second s"; Get-Content "$folder/crash.log" -ErrorAction SilentlyContinue; exit 1 }
  $window = $app.MainWindowHandle
  if ($window -eq 0) { continue }
  if (-not $app.Responding -or [Native.Shown]::IsHungAppWindow($window)) { $stuck++ }
}
$area = New-Object int[] 4
[Native.Shown]::GetClientRect($window, $area) | Out-Null
$canvas = [Native.Shown]::GetDC($window)
$dots = foreach ($share in 0.02, 0.3, 0.6, 0.97) { "{0:X6}" -f [Native.Shown]::GetPixel($canvas, [int]($area[2] * $share), [int]($area[3] * 0.985)) }
$good = $stuck -eq 0 -and ($dots | Where-Object { $_ -ne "FFFFFF" -and $_ -ne "000000" }).Count -ge 2
"OPENED $Label good: $good, stuck for $stuck of $Seconds s, maximized: $([Native.Shown]::IsZoomed($window)), size $($area[2])x$($area[3]), colours $($dots -join ' '), processor $([Math]::Round($app.TotalProcessorTime.TotalSeconds, 1)) s"
Stop-Process $app -Force
Start-Sleep 1
if (-not $good) { $global:failed = $true }
