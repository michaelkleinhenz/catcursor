# Runs the app on a real desktop, moves the mouse and checks what the cat does.
param([string]$Exe = "target\release\catcursor.exe", [string]$Out = "target\test")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path (Resolve-Path $Out) "log.txt"

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, IntPtr extra);
    [DllImport("user32.dll")] public static extern IntPtr LoadCursorW(IntPtr module, IntPtr id);
    [DllImport("user32.dll")] public static extern bool DrawIcon(IntPtr dc, int x, int y, IntPtr icon);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[Native]::SetProcessDPIAware() | Out-Null

function Shot($name) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size)
    $picture.Save((Join-Path (Resolve-Path $Out) "$name.png"))
}
# How many pixels the system's arrow paints; none while it is replaced.
function ArrowPixels {
    $picture = New-Object System.Drawing.Bitmap 48, 48
    $graphics = [System.Drawing.Graphics]::FromImage($picture)
    $graphics.Clear([System.Drawing.Color]::Red)
    $dc = $graphics.GetHdc()
    [Native]::DrawIcon($dc, 0, 0, [Native]::LoadCursorW([IntPtr]::Zero, [IntPtr]32512)) | Out-Null
    $graphics.ReleaseHdc($dc)
    $count = 0
    foreach ($x in 0..47) { foreach ($y in 0..47) { if ($picture.GetPixel($x, $y).ToArgb() -ne [System.Drawing.Color]::Red.ToArgb()) { $count++ } } }
    $count
}
function Move($x, $y, $dx, $dy, $steps) {
    [Native]::SetCursorPos($x, $y) | Out-Null
    for ($i = 0; $i -lt $steps; $i++) { [Native]::mouse_event(1, $dx, $dy, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
}
$script:failed = $false
function Check($name, $ok) {
    if ($ok) { Write-Output "ok      $name" } else { Write-Output "FAILED  $name"; $script:failed = $true }
}
function Seen($pattern) { (Get-Content $log -Raw) -match $pattern }

$before = ArrowPixels
$settings = Join-Path $env:APPDATA "CatCursor\settings.txt"
New-Item -ItemType Directory -Force (Split-Path $settings) | Out-Null
"size = 96`nrest_delay = 5" | Set-Content $settings

$app = Start-Process $Exe -ArgumentList "--log", "`"$log`"" -PassThru
Start-Sleep 3
Check "starts" (-not $app.HasExited)
Move 300 300 6 2 40; Start-Sleep -Milliseconds 300; Shot "walk"
Check "walks" (Seen "Walk cat=True|Walk cat=true")
Check "replaces the arrow" ((ArrowPixels) -eq 0 -and $before -gt 0)
foreach ($b in @(@(2, 4, "LeftPaw"), @(8, 16, "RightPaw"), @(32, 64, "BothPaws"))) {
    [Native]::mouse_event($b[0], 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [Native]::mouse_event($b[1], 0, 0, 0, [IntPtr]::Zero); Start-Sleep 1
    Check $b[2] (Seen $b[2])
}
foreach ($i in 1..6) { [Native]::mouse_event(0x800, 0, 0, -120, [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
Shot "roll"; Start-Sleep 1
Check "rolls" (Seen "Roll")
Start-Sleep 12; Shot "sleep"
Check "sleeps" (Seen "Sleep")
Check "logs no errors" (-not (Seen "error:"))

# A crash must not leave the user without a pointer.
Stop-Process -Id $app.Id -Force
Start-Sleep 2
Check "arrow is back after a crash" ((ArrowPixels) -eq $before)
Start-Sleep 1
Check "no process is left over" (-not (Get-Process catcursor -ErrorAction SilentlyContinue))

"size = 96`ndistance = 40`nshow_system_pointer = true`ncoat = orange" | Set-Content $settings
$app = Start-Process $Exe -ArgumentList "--log", "`"$log`"" -PassThru
Start-Sleep 2
Move 300 300 6 2 40; Start-Sleep 1; Shot "distance"
Check "keeps the arrow if asked to" ((ArrowPixels) -eq $before -and (Seen "system_pointer=true"))
Stop-Process -Id $app.Id -Force
Remove-Item $settings

Write-Output "--- log of the second run"; Get-Content $log
if ($script:failed) { exit 1 }
