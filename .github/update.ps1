# Installs old\Falkonda-Setup.exe and lets it renew itself from the public release, by hand in the window as a person would.
$ErrorActionPreference = "Stop"
$folder = "$env:LOCALAPPDATA\Programs\Falkonda"
$program = "$folder\Falkonda.exe"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Hand -Name Mouse -MemberDefinition '[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);'
function Picture($name) {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$pwd\$name.png")
}
function Click($x, $y) {
    [Windows.Forms.Cursor]::Position = New-Object Drawing.Point $x, $y
    Start-Sleep 1
    [Hand.Mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [Hand.Mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep 3
}
function Wait-For($what, $test) {
    for ($i = 0; $i -lt 240; $i++) { if (& $test) { echo "yes: $what"; return }; Start-Sleep 1 }
    Picture "waited-in-vain"
    Get-ChildItem -Recurse $folder -Exclude *.patch | Select-Object FullName, Length | Format-Table -AutoSize | Out-String -Width 200
    Get-Content "$folder\next\setup.log" -Tail 60 -ErrorAction SilentlyContinue
    throw "waited in vain: $what"
}
# Only its date: whoever reads the file while the setup replaces it stops the setup.
function Made { (Get-Item $program -ErrorAction SilentlyContinue).LastWriteTimeUtc }

Set-DisplayResolution -Width 1920 -Height 1080 -Force
$end = Start-Process old\Falkonda-Setup.exe "/VERYSILENT /SUPPRESSMSGBOXES" -Wait -PassThru
if ($end.ExitCode) { throw "the old version could not be installed" }
$ecad = "$folder\bin\ecad.exe"
$said = (& $ecad upgrade --look | Out-String)
echo $said
if ($said -notmatch "Falkonda (\S+) is out, this is (\S+)\.") { throw "it does not find the new version" }
$new = $Matches[1]; $old = $Matches[2]
curl.exe -sSfLO https://raw.githubusercontent.com/falkonda/falkonda-ecad/main/examples/blinker.kern
& $ecad new blinker/blinker; & $ecad script blinker/blinker.kicad_sch blinker.kern | Out-Null; & $ecad make blinker/blinker.kicad_sch | Out-Null
$board = (Get-Item blinker\blinker.kicad_pcb).FullName
$before = Made

$window = Start-Process $program "`"$board`"" -PassThru
Wait-For "it fetches $new by itself" { Test-Path "$folder\next\Falkonda-Setup.exe" }
# the sign comes only while nobody points at the bar
[Windows.Forms.Cursor]::Position = New-Object Drawing.Point 900, 700
Start-Sleep 15
Picture "1-ready"
# "New version …" at the top right, then "Restart and update" in the panel below it. Its height goes by the first four points of
# docs/release-notes.md; `pretend` of ecad-renew shows it on Linux before a release.
Click 1525 22
Picture "2-what-is-new"
Click 1689 422
Wait-For "$old ended" { (Test-Path "$folder\before\version") -and (Made) -and (Made) -ne $before }
Wait-For "$new opened the board again" { Get-CimInstance Win32_Process -Filter "Name = 'Falkonda.exe'" | Where-Object { $_.CommandLine -like "*blinker.kicad_pcb*" } }
Start-Sleep 75
Picture "3-after"
if (!(Get-Process Falkonda -ErrorAction SilentlyContinue)) { throw "it ended" }
$said = (& $ecad upgrade --look | Out-String)
echo $said
if ($said -notmatch [regex]::Escape("Falkonda $new is the newest version")) { throw "it is not $new" }
if ((Get-Content "$folder\before\version") -ne $old) { throw "the way back is missing" }
echo "$old has renewed itself to $new"
