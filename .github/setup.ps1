# Tries what the setup asks and remembers, on a real Windows. The programs in it are stand-ins, so this takes a minute:
# only the setup is tried here. That the program then shows what was chosen is tested by the program itself.
$ErrorActionPreference = "Stop"
$folder = "$env:LOCALAPPDATA\Programs\Falkonda"
$inno = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
$ui = [Windows.Automation.AutomationElement]

function Make($name, $file) {
    New-Item -ItemType Directory -Force "$name\bin", "$name\licences" | Out-Null
    foreach ($f in "Falkonda.exe", "cad-exchange.exe", "bin\ecad.exe") { Copy-Item C:\Windows\System32\where.exe "$name\$f" }
    Copy-Item LICENSE "$name\licences\LICENSE"
    & $inno /Q /DVersion=9.9.9 /DBuild=9.9.9 "/DFolder=$pwd\$name" "/O$pwd" "/F$file" crates\falkonda\windows\setup.iss
    if ($LASTEXITCODE) { throw "Inno Setup: $LASTEXITCODE" }
}
function Install($more) {
    $end = Start-Process .\Try-Setup.exe "/VERYSILENT /SUPPRESSMSGBOXES $more" -Wait -PassThru
    if ($end.ExitCode) { throw "the setup ended with $($end.ExitCode)" }
}
function Remove {
    if (!(Test-Path "$folder\unins000.exe")) { return }
    Start-Process "$folder\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES" -Wait
    $left = { Get-ChildItem -Recurse -File $folder -ErrorAction SilentlyContinue }
    for ($i = 0; $i -lt 40 -and (& $left); $i++) { Start-Sleep -Milliseconds 500 }
    if (& $left) { & $left; throw "something stayed behind" }
    # a folder that was there before the setup is not taken away by it
    Start-Sleep 1
    Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
}
function Chosen { if (Test-Path "$folder\chosen") { Get-Content "$folder\chosen" -Raw } else { "nothing" } }
function Expect($what, $is, $wanted) { if ("$is" -ne "$wanted") { Picture "wrong"; throw "${what}: $is, not $wanted" }; echo "yes: $what ($is)" }
# the pictures are beside the run; $env:SHOW also writes the window into the log, where it can be read without them
function Picture($name) {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$pwd\$name.png")
    $w = if ($env:SHOW) { $ui::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.ClassName -eq "TWizardForm" } }
    if ($w) {
        $r = $w.Current.BoundingRectangle
        $part = $picture.Clone([Drawing.Rectangle]::new($r.X, $r.Y, $r.Width, $r.Height), $picture.PixelFormat)
        $bytes = New-Object IO.MemoryStream
        $part.Save($bytes, [Drawing.Imaging.ImageFormat]::Png)
        echo "PICTURE $name $([Convert]::ToBase64String($bytes.ToArray()))" | Out-Host
    }
}

Make "stand-in" "Try-Setup"

# --- without a window ---
Install ""
Expect "nobody said anything, so the program asks" (Chosen) "nothing"
Install ""
Expect "a new version over it keeps both" (Chosen) "before"
Remove
foreach ($u in "parts", "boards", "both") { Install "/USES=$u"; Expect "said to the setup" (Chosen) $u; Install ""; Expect "an update leaves the answer" (Chosen) $u; Remove }
Install "/USES=nonsense"
Expect "a word it does not know" (Chosen) "nothing"
Remove
# the app for circuit boards alone renews itself to this one
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item LICENSE "$folder\LICENSE.txt"
Install "/RENEW=`"$folder\Falkonda.exe`""
Expect "who had circuit boards alone" (Chosen) "boards"
Remove

# --- files that another program opened before, and an icon ---
function Opens($ending) { (Get-ItemProperty "HKCU:\Software\Classes\.$ending" -ErrorAction SilentlyContinue)."(default)" }
function Give($ending, $to) { New-Item -Force "HKCU:\Software\Classes\.$ending" | Out-Null; Set-Item "HKCU:\Software\Classes\.$ending" $to }
$icon = "$([Environment]::GetFolderPath('Desktop'))\Falkonda.lnk"
New-Item -Force "HKCU:\Software\Classes\Other.step" | Out-Null
Give "step" "Other.step"
Install "/USES=both /TASKS=files,parts,desktop"
Expect "STEP files were asked for" (Opens "step") "Falkonda.step"
Expect "and an icon" (Test-Path $icon) "True"
Install ""
Expect "they stay after an update" (Opens "step") "Falkonda.step"
Expect "the icon too" (Test-Path $icon) "True"
Give "kicad_pcb" "Other.board"
Remove-Item $icon
Install ""
Expect "an update does not take back what was given to another program" (Opens "kicad_pcb") "Other.board"
Expect "nor the icon that was thrown away" (Test-Path $icon) "False"
# it is open
$open = [IO.File]::Open("$folder\Falkonda.exe", "Open", "Read", "Read")
Start-Process "$folder\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES" -Wait
Start-Sleep 4
Expect "nothing is removed while it is open" ((Test-Path "$folder\bin\ecad.exe") -and (Test-Path "$folder\unins000.exe")) "True"
$open.Close()
$path = (Get-Item HKCU:\Environment).GetValue("Path", "", "DoNotExpandEnvironmentNames")
Expect "the command is in the PATH" ($path -like "*$folder\bin*") "True"
Remove
Expect "STEP files go back to the other program" (Opens "step") "Other.step"
Expect "what it never opened stays" (Opens "kicad_pcb") "Other.board"
$key = Get-Item "HKCU:\Software\Classes\.stp" -ErrorAction SilentlyContinue
Expect "no empty value hides what the computer opens" ($key -and $key.GetValueNames() -contains "") "False"
$path = (Get-Item HKCU:\Environment).GetValue("Path", "", "DoNotExpandEnvironmentNames")
Expect "and the command is gone from the PATH" ($path -like "*Falkonda*") "False"
"step", "kicad_pcb" | ForEach-Object { Remove-Item -Recurse "HKCU:\Software\Classes\.$_" -ErrorAction SilentlyContinue }

# --- by hand, as a person ---
function Window {
    for ($i = 0; $i -lt 60; $i++) {
        $w = $ui::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.ClassName -eq "TWizardForm" }
        if ($w) { return $w }
        Start-Sleep -Milliseconds 500
    }
    Picture "no-window"; throw "the setup shows no window"
}
function Find($name) {
    $all = (Window).FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)
    $all | Where-Object { ($_.Current.Name -replace "&", "") -like $name -and !$_.Current.IsOffscreen } | Select-Object -First 1
}
function Press($keys) { [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 700 }
function Next-Page { Press "%n" }
function Shows($words) {
    for ($i = 0; $i -lt 20; $i++) { if (Find $words) { return $true }; Start-Sleep -Milliseconds 300 }
    return $false
}
function To-Question {
    # both boxes are ticked beforehand, as far as they are there
    Start-Process .\Try-Setup.exe "/MERGETASKS=files,parts"
    $w = Window
    Start-Sleep 1
    try { $w.SetFocus() } catch {}
    Press "%a"
    Next-Page
    if (!(Shows "What do you want to make*")) { Next-Page }
}
To-Question
Picture "1-asked"
Expect "the question is there" (Shows "What do you want to make*") "True"
Expect "Next is off until something is picked" (Find "Next*").Current.IsEnabled "False"
Press "{ENTER}"
Expect "and Enter goes nowhere" (Shows "What do you want to make*") "True"
# the second one
Press "{DOWN}"; Press "{DOWN}"; Press " "
Picture "2-picked"
Expect "Next is on now" (Find "Next*").Current.IsEnabled "True"
Next-Page
Picture "3-boxes"
Next-Page
Press "%i"
for ($i = 0; $i -lt 60 -and !(Test-Path "$folder\chosen"); $i++) { Start-Sleep -Milliseconds 500 }
Start-Sleep 2
Picture "4-done"
Expect "what was picked by hand" (Chosen) "boards"
Expect "KiCad files open with it" (Opens "kicad_pcb") "Falkonda.kicad_pcb"
Expect "STEP files do not, as nobody was asked about them" (Opens "step") ""
Press "%f"
Start-Sleep 2
# a second time over it
To-Question
Picture "5-again"
Expect "whoever has it is not asked again" (Shows "What do you want to make*") "False"
Get-Process Try-Setup* | Stop-Process -Force
Start-Sleep 2
Remove
echo "The setup asks, and remembers what was said."
