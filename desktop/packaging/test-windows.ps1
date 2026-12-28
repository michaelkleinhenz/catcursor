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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string type, string title);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
}
"@
[Native]::SetProcessDPIAware() | Out-Null

function Shot($name) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size)
    $picture.Save((Join-Path (Resolve-Path $Out) "$name.png"))
    $picture
}
# Compares two screenshots: the orange cat has to be there, and only the cat.
function CheckPicture($name, $empty, $picture) {
    $changed = 0; $fur = 0
    for ($x = 0; $x -lt $picture.Width; $x++) {
        for ($y = 0; $y -lt $picture.Height - 60; $y++) {
            $p = $picture.GetPixel($x, $y)
            if ($p.ToArgb() -ne $empty.GetPixel($x, $y).ToArgb()) { $changed++ }
            if ([Math]::Abs($p.R - 240) + [Math]::Abs($p.G - 143) + [Math]::Abs($p.B - 51) -lt 12) { $fur++ }
        }
    }
    Check "$name is on screen ($fur of $changed changed pixels are fur)" ($fur -gt 1000 -and $changed -lt 25000)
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
function MoveMouse($x, $y, $dx, $dy, $steps) {
    [Native]::SetCursorPos($x, $y) | Out-Null
    for ($i = 0; $i -lt $steps; $i++) { [Native]::mouse_event(1, $dx, $dy, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
}
# Opens the tray menu like a right click on the icon does, then presses keys.
function UseMenu([byte[]]$keys) {
    $tray = [Native]::FindWindowW("tray_icon_app", [NullString]::Value)
    [Native]::PostMessageW($tray, 6002, [IntPtr]::Zero, [IntPtr]0x204) | Out-Null
    Start-Sleep 1
    foreach ($key in $keys) {
        [Native]::keybd_event($key, 0, 0, [IntPtr]::Zero); [Native]::keybd_event($key, 0, 2, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 400
        if ($key -eq $keys[-2]) { Shot "menu" | Out-Null }
    }
    Start-Sleep 1
}
$up, $right, $down, $enter = 0x26, 0x27, 0x28, 0x0D
$script:failed = $false
function Check($name, $ok) {
    if ($ok) { Write-Output "ok      $name" } else { Write-Output "FAILED  $name"; $script:failed = $true }
}
function Seen($pattern) { (Get-Content $log -Raw) -match $pattern }

$before = ArrowPixels
$settings = Join-Path $env:APPDATA "CatCursor\settings.txt"
New-Item -ItemType Directory -Force (Split-Path $settings) | Out-Null
$empty = Shot "empty"
"coat = orange`nsize = 96`nrest_delay = 5" | Set-Content $settings

$app = Start-Process $Exe -ArgumentList "--log", "`"$log`"" -PassThru
Start-Sleep 3
Check "starts" (-not $app.HasExited)
MoveMouse 300 300 6 2 40; Start-Sleep -Milliseconds 300; CheckPicture "the walking cat" $empty (Shot "walk")
Check "walks" (Seen "Walk cat=True|Walk cat=true")
Check "replaces the arrow" ((ArrowPixels) -eq 0 -and $before -gt 0)
foreach ($b in @(@(2, 4, "LeftPaw"), @(8, 16, "RightPaw"), @(32, 64, "BothPaws"))) {
    [Native]::mouse_event($b[0], 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [Native]::mouse_event($b[1], 0, 0, 0, [IntPtr]::Zero); Start-Sleep 1
    Check $b[2] (Seen $b[2])
}
foreach ($i in 1..6) { [Native]::mouse_event(0x800, 0, 0, -120, [IntPtr]::Zero); Start-Sleep -Milliseconds 80 }
Shot "roll" | Out-Null; Start-Sleep 1
Check "rolls" (Seen "Roll")
Start-Sleep 12; CheckPicture "the sleeping cat" $empty (Shot "sleep")
Check "sleeps" (Seen "Sleep")
Check "logs no errors" (-not (Seen "error:"))

Write-Output "--- log of the first run"; Get-Content $log
Write-Output "memory: $([int]((Get-Process -Id $app.Id).WorkingSet64 / 1MB)) MB, processor time: $((Get-Process -Id $app.Id).TotalProcessorTime.TotalSeconds) s"

# A crash must not leave the user without a pointer.
Stop-Process -Id $app.Id -Force
Start-Sleep 2
Check "arrow is back after a crash" ((ArrowPixels) -eq $before)
Start-Sleep 1
Check "no process is left over" (-not (Get-Process catcursor -ErrorAction SilentlyContinue))

"size = 96`ndistance = 40`nshow_system_pointer = true`ncoat = orange" | Set-Content $settings
$app = Start-Process $Exe -ArgumentList "--log", "`"$log`"" -PassThru
Start-Sleep 2
MoveMouse 300 300 6 2 40; Start-Sleep 1; CheckPicture "the cat at a distance" $empty (Shot "distance")
Check "keeps the arrow if asked to" ((ArrowPixels) -eq $before -and (Seen "system_pointer=true"))
UseMenu $down, $right, $enter
Check "the menu changes the coat" ((Get-Content $settings -Raw) -match "coat = black")
UseMenu $down, $down, $down, $right, $enter
Check "the menu changes the distance" ((Get-Content $settings -Raw) -match "distance = 0")

$cover = Start-Process pwsh -PassThru -ArgumentList "-NoProfile", "-Command", @"
Add-Type -AssemblyName System.Windows.Forms
`$form = New-Object System.Windows.Forms.Form -Property @{ FormBorderStyle = 'None'; WindowState = 'Maximized'; TopMost = `$true }
`$form.Add_Shown({ `$form.Activate() })
`$form.ShowDialog()
"@
Start-Sleep 5; MoveMouse 400 300 4 2 20; Shot "fullscreen" | Out-Null
Stop-Process -Id $cover.Id; Start-Sleep 1
Check "leaves fullscreen windows alone" (Seen "cat=false")
Check "comes back afterwards" ((Get-Content $log)[-1] -match "cat=true")

UseMenu $up, $enter
Check "quits from the menu" $app.HasExited
Check "arrow is there after quitting" ((ArrowPixels) -eq $before)
if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
Remove-Item $settings

Write-Output "--- log"; Get-Content $log
if ($script:failed) { exit 1 }
