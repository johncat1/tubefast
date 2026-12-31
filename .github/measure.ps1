Add-Type -AssemblyName System.Windows.Forms, System.Drawing
foreach ($pair in @(@("old", "old/drift-arm64.exe"), @("new", "new/drift-test-arm64.exe"))) {
  $name, $program = $pair
  $app = Start-Process (Resolve-Path $program) "--profile try-$name" -PassThru
  Start-Sleep 30
  $app.Refresh()
  if ($app.HasExited) {
    "$name closed by itself with code $($app.ExitCode)"
  } else {
    $before = $app.TotalProcessorTime
    Start-Sleep 20
    $app.Refresh()
    $cpu = ($app.TotalProcessorTime - $before).TotalSeconds / 20 * 100
    "{0}: {1:N1} MB private, {2:N1} MB working set, {3:N2}% of one core, {4} threads, title '{5}'" -f $name, ($app.PrivateMemorySize64 / 1MB), ($app.WorkingSet64 / 1MB), $cpu, $app.Threads.Count, $app.MainWindowTitle
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$PWD/$name.png")
    Stop-Process $app
  }
  $log = "$env:APPDATA/tubefast-try-$name/data/crash.log"
  if (Test-Path $log) { Get-Content $log }
}
