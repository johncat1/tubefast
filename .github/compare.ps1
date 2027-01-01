param([string]$Label, [string]$Exe, [string[]]$Arguments = @(), [string[]]$Names, [int]$Settle = 60, [int]$Seconds = 30, [switch]$Minimize)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Compared -Name Window -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int how); [DllImport("user32.dll")] public static extern bool MoveWindow(System.IntPtr window, int x, int y, int width, int height, bool paint); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[Compared.Window]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force shots | Out-Null
Get-Process -Name $Names -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 3
if ($Arguments.Count) { Start-Process $Exe -ArgumentList $Arguments } else { Start-Process $Exe }
Start-Sleep 30
$windows = Get-Process -Name $Names -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0
$windows | ForEach-Object { [Compared.Window]::ShowWindow($_.MainWindowHandle, 9) | Out-Null; [Compared.Window]::MoveWindow($_.MainWindowHandle, 0, 0, 1920, 1080, $true) | Out-Null }
Start-Sleep $Settle
Get-Process | Where-Object MainWindowHandle -ne 0 | ForEach-Object { "WINDOW $($_.ProcessName): $($_.MainWindowTitle)" }
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
$small = New-Object System.Drawing.Bitmap $picture, 960, ([int](960 * $area.Height / $area.Width))
$memory = New-Object IO.MemoryStream
$small.Save($memory, [System.Drawing.Imaging.ImageFormat]::Jpeg)
$text = [Convert]::ToBase64String($memory.ToArray())
"PICTURE-START $($Label -replace ' ', '-')"
for ($at = 0; $at -lt $text.Length; $at += 4000) { "PIC:" + $text.Substring($at, [Math]::Min(4000, $text.Length - $at)) }
"PICTURE-END $($Label -replace ' ', '-')"
function Weigh([string]$State) {
  $before = @{}
  Get-Process -Name $Names -ErrorAction SilentlyContinue | ForEach-Object { $before[$_.Id] = $_.TotalProcessorTime.TotalMilliseconds }
  Start-Sleep $Seconds
  $spent = 0
  $running = Get-Process -Name $Names -ErrorAction SilentlyContinue
  $running | ForEach-Object { if ($before.ContainsKey($_.Id)) { $spent += $_.TotalProcessorTime.TotalMilliseconds - $before[$_.Id] } }
  $ids = $running.Id
  $private = (Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } | Measure-Object WorkingSetPrivate -Sum).Sum
  "COMPARED {0}, {1}: memory in Task Manager {2:N1} MB, {3} processes, CPU {4:N2}% of the machine" -f $Label, $State, ($private / 1MB), @($ids).Count, ($spent / ($Seconds * 10) / [Environment]::ProcessorCount)
}
Weigh "open"
if ($Minimize) {
  $windows | ForEach-Object { [Compared.Window]::ShowWindow($_.MainWindowHandle, 6) | Out-Null }
  Start-Sleep 60
  Weigh "minimized"
}
Get-Process -Name $Names -ErrorAction SilentlyContinue | Stop-Process -Force
