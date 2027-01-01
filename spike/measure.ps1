param([string]$Exe, [string]$Label, [string[]]$Arguments = @(), [int]$Settle = 15, [int]$Seconds = 20, [string]$Out = "shots")
New-Item -ItemType Directory -Force $Out | Out-Null
$start = @{ FilePath = $Exe; PassThru = $true }
if ($Arguments.Count) { $start.ArgumentList = $Arguments }
$app = Start-Process @start
Start-Sleep $Settle
$app.Refresh()
if ($app.HasExited) { "$Label exited with $($app.ExitCode)"; exit 0 }
$before = $app.TotalProcessorTime.TotalMilliseconds
Start-Sleep $Seconds
$app.Refresh()
$after = $app.TotalProcessorTime.TotalMilliseconds
$private = (Get-Counter "\Process($([IO.Path]::GetFileNameWithoutExtension($Exe))*)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples | Select-Object -First 1
$line = "{0}: working set {1:N1} MB, private working set {2:N1} MB, committed {3:N1} MB, CPU {4:N2}% of one core, threads {5}" -f $Label, ($app.WorkingSet64/1MB), ($private.CookedValue/1MB), ($app.PrivateMemorySize64/1MB), (($after-$before)/($Seconds*10)), $app.Threads.Count
$line | Tee-Object -Append "$Out/numbers.txt"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.SystemInformation]::VirtualScreen
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
$canvas = [System.Drawing.Graphics]::FromImage($picture)
$canvas.CopyFromScreen($area.Left, $area.Top, 0, 0, $picture.Size)
$picture.Save("$PWD/$Out/$Label.png")
Stop-Process $app -Force
