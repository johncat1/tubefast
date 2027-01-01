Add-Type -AssemblyName System.Windows.Forms
$cover = New-Object System.Windows.Forms.Form
$cover.FormBorderStyle = "None"
$cover.WindowState = "Maximized"
$cover.TopMost = $true
$cover.BackColor = "Black"
[System.Windows.Forms.Application]::Run($cover)
