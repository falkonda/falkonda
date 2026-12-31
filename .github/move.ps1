# Installs old\Falkonda-Setup.exe, the app for circuit boards alone, and lets it renew itself to new\Falkonda-Setup.exe:
# by hand in the window as a person would, then again by its command.
$ErrorActionPreference = "Stop"
$folder = "$env:LOCALAPPDATA\Programs\Falkonda"
$program = "$folder\Falkonda.exe"
$ecad = "$folder\bin\ecad.exe"
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Hand -Name Win -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Box { public int L, T, R, B; }
[StructLayout(LayoutKind.Sequential)] public struct Spot { public int X, Y; }
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Box b);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref Spot s);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
'@
function Picture($name) {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$pwd\$name.png")
}
function Wait-For($what, $test) {
    for ($i = 0; $i -lt 240; $i++) { if (& $test) { echo "yes: $what"; return }; Start-Sleep 1 }
    Picture "waited-in-vain"
    Get-ChildItem -Recurse $folder | Select-Object FullName, Length | Format-Table -AutoSize | Out-String -Width 200
    Get-Content "$folder\next\setup.log" -Tail 60 -ErrorAction SilentlyContinue
    throw "waited in vain: $what"
}
function Expect($what, $test) { if (!(& $test)) { Picture "wrong"; throw "no: $what" }; echo "yes: $what" }
# The inside of the window, wherever it stands: x from its right side or its middle, y from its lower side or its middle.
function Click($right, $down, $middle) {
    $w = (Get-Process Falkonda | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle
    $b = New-Object Hand.Win+Box; $s = New-Object Hand.Win+Spot
    [Hand.Win]::GetClientRect($w, [ref]$b) | Out-Null; [Hand.Win]::ClientToScreen($w, [ref]$s) | Out-Null
    [Hand.Win]::SetForegroundWindow($w) | Out-Null
    $x = $s.X + $(if ($middle) { $b.R / 2 } else { $b.R }) + $right
    $y = $s.Y + $(if ($middle) { $b.B / 2 } else { $b.B }) + $down
    [Windows.Forms.Cursor]::Position = New-Object Drawing.Point ([int]$x), ([int]$y)
    Start-Sleep 1
    [Hand.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [Hand.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep 3
}
function Install-Old {
    $end = Start-Process old\Falkonda-Setup.exe "/VERYSILENT /SUPPRESSMSGBOXES" -Wait -PassThru
    if ($end.ExitCode) { throw "0.2.0 could not be installed" }
    Expect "0.2.0 is alone" { !(Test-Path "$folder\cad-exchange.exe") }
}
# the new program is there and the setup, which lies in "next", has ended
function Is-New { (Test-Path "$folder\cad-exchange.exe") -and !(Get-Process Falkonda-Setup* -ErrorAction SilentlyContinue) }
function Remove {
    Stop-Process -Name Falkonda -ErrorAction SilentlyContinue
    Start-Sleep 2
    Start-Process "$folder\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES" -Wait
    for ($i = 0; $i -lt 60 -and (Test-Path "$folder\Falkonda.exe"); $i++) { Start-Sleep 1 }
    Start-Sleep 3
    if (Test-Path $folder) { Get-ChildItem -Recurse $folder | Select-Object FullName; throw "something stayed behind" }
}

Set-DisplayResolution -Width 1920 -Height 1080 -Force
Start-Process ecad-old\target\debug\examples\pretend.exe "$version new\Falkonda-Setup.exe `"$((Get-Content docs\last-ecad.md -Raw).Replace('"', "'"))`"" -RedirectStandardOutput address.txt
Wait-For "somebody plays GitHub" { Get-Content address.txt -ErrorAction SilentlyContinue }
$env:ECAD_RENEW_FROM = Get-Content address.txt | Select-Object -First 1

# --- in the window ---
Install-Old
& $ecad new blinker/blinker; & $ecad script blinker/blinker.kicad_sch ecad-old\examples\blinker.kern | Out-Null; & $ecad make blinker/blinker.kicad_sch | Out-Null
$board = (Get-Item blinker\blinker.kicad_pcb).FullName
Start-Process $program "`"$board`""
Wait-For "it fetches $version by itself" { Test-Path "$folder\next\about.json" }
Start-Sleep 20
Picture "1-ready"
# "Version … is ready" in the lower right corner, then "Restart into …". Read off on Linux, where the inside looks the same.
Click -351 -13 $false
Picture "2-what-is-new"
Click 169 151 $true
Wait-For "$version is in place" { Is-New }
Wait-For "it opened the board again" { Get-CimInstance Win32_Process -Filter "Name = 'Falkonda.exe'" | Where-Object { $_.CommandLine -like "*blinker.kicad_pcb*" } }
Start-Sleep 60
Picture "3-after"
Expect "it runs" { Get-Process Falkonda -ErrorAction SilentlyContinue }
Expect "it has read that only circuit boards show" { !(Test-Path "$folder\chosen") }
Expect "the setup that brought it is gone" { !(Test-Path "$folder\next\Falkonda-Setup.exe") }
Stop-Process -Name Falkonda
Start-Sleep 3
Start-Process $program
Start-Sleep 45
Picture "4-first-page"
Expect "it starts again" { Get-Process Falkonda -ErrorAction SilentlyContinue }
Remove

# --- by its command ---
Install-Old
& $ecad upgrade
if ($LASTEXITCODE) { throw "ecad upgrade: $LASTEXITCODE" }
Wait-For "$version is in place, by the command" { Is-New }
Expect "circuit boards were chosen" { (Get-Content "$folder\chosen" -Raw) -eq "boards" }
Remove
echo "0.2.0 has moved to $version"
