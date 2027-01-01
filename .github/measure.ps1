param([string]$Exe, [string]$Label, [ValidateSet("open", "covered", "minimized")][string]$State = "open", [int]$Settle = 20, [int]$Seconds = 30, [switch]$Picture)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Native -Name Window -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int how); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool PrintWindow(System.IntPtr window, System.IntPtr canvas, uint how); [DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr window, int[] area);'
[Native.Window]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force shots | Out-Null
$app = Start-Process $Exe -PassThru
Start-Sleep $Settle
$app.Refresh()
if ($app.HasExited) { "$Label exited with $($app.ExitCode)"; exit 1 }
$cover = $null
if ($State -eq "minimized") { [Native.Window]::ShowWindow($app.MainWindowHandle, 6) | Out-Null }
if ($State -eq "covered") {
  $form = 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = "None"; $f.WindowState = "Maximized"; $f.TopMost = $true; $f.BackColor = "Black"; [Windows.Forms.Application]::Run($f)'
  $cover = Start-Process pwsh -ArgumentList "-NoProfile", "-Command", $form -PassThru -WindowStyle Hidden
}
if ($State -ne "open") { Start-Sleep 20 }
$app.Refresh()
$before = $app.TotalProcessorTime.TotalMilliseconds
Start-Sleep $Seconds
$app.Refresh()
$after = $app.TotalProcessorTime.TotalMilliseconds
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
$private = (Get-Counter "\Process($name*)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples | Select-Object -First 1
$share = ($after - $before) / ($Seconds * 10)
"MEASURED {0}, {1}: memory in Task Manager {2:N1} MB, whole working set {3:N1} MB, committed {4:N1} MB, CPU {5:N2}% of one core = {6:N3}% of the machine, {7} threads" -f $Label, $State, ($private.CookedValue / 1MB), ($app.WorkingSet64 / 1MB), ($app.PrivateMemorySize64 / 1MB), $share, ($share / [Environment]::ProcessorCount), $app.Threads.Count
function Shoot([string]$Name) {
  $app.Refresh()
  $area = New-Object int[] 4
  [Native.Window]::GetClientRect($app.MainWindowHandle, $area) | Out-Null
  $picture = New-Object System.Drawing.Bitmap $area[2], $area[3]
  $canvas = [System.Drawing.Graphics]::FromImage($picture)
  $paper = $canvas.GetHdc()
  [Native.Window]::PrintWindow($app.MainWindowHandle, $paper, 3) | Out-Null
  $canvas.ReleaseHdc($paper)
  $picture.Save("$PWD/shots/$Name.png")
  $codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"
  $settings = New-Object System.Drawing.Imaging.EncoderParameters 1
  $settings.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), 62L
  $memory = New-Object IO.MemoryStream
  $picture.Save($memory, $codec, $settings)
  $text = [Convert]::ToBase64String($memory.ToArray())
  "PICTURE-START $Name"
  for ($at = 0; $at -lt $text.Length; $at += 4000) { "PIC:" + $text.Substring($at, [Math]::Min(4000, $text.Length - $at)) }
  "PICTURE-END $Name"
}
if ($Picture -and $State -eq "open") { Shoot $Label }
if ($State -ne "open") {
  if ($cover) { Stop-Process $cover -Force }
  [Native.Window]::ShowWindow($app.MainWindowHandle, 9) | Out-Null
  Start-Sleep -Milliseconds 700
  Shoot "$Label-back-from-$State"
}
Stop-Process $app -Force
