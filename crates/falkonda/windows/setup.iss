; The installer for Windows, made by `cargo xtask windows` with Inno Setup 6. It began as the one of the board app.
; For one user, without a password. Designs and settings stay when it is taken away.

#define Name "Falkonda"
#define Home "https://github.com/falkonda/falkonda"

[Setup]
; Never change this: by it an older version is found and replaced. The board app alone has the same, so this one takes its place.
AppId={{B6B0C3E4-52D7-4C0B-9C6E-6F1E3F0A7D21}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} ({#Build})
AppPublisher={#Name}
AppPublisherURL={#Home}
AppSupportURL={#Home}/issues
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
DisableDirPage=auto
LicenseFile={#Folder}\licences\LICENSE
SetupIconFile=falkonda.ico
UninstallDisplayIcon={app}\Falkonda.exe
UninstallDisplayName={#Name}
OutputBaseFilename=Falkonda-Setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
Compression=lzma2/max
SolidCompression=yes
; Both programs hold the same libraries. With room for a whole one, these are packed only once.
LZMADictionarySize=262144
LZMAUseSeparateProcess=yes
WizardStyle=modern
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes

[Tasks]
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked
Name: files; Description: "Open KiCad files with {#Name} on a double click"; Flags: unchecked; Check: HasBoards
Name: parts; Description: "Open STEP files with {#Name} on a double click"; Flags: unchecked; Check: HasParts

[Files]
; The folder is laid out by `cargo xtask windows`.
; The small one first: what the next one shares with it then lies near enough to be packed only once.
Source: "{#Folder}\bin\ecad.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "{#Folder}\Falkonda.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Folder}\cad-exchange.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Folder}\licences\*"; DestDir: "{app}\licences"; Flags: ignoreversion recursesubdirs

[InstallDelete]
; What the board app alone has fetched or kept to renew itself is of no use to this one, and must not be offered as a version of it.
Type: filesandordirs; Name: "{app}\next"; Check: WasBoardApp
Type: filesandordirs; Name: "{app}\before"; Check: WasBoardApp
Type: files; Name: "{app}\news.json"; Check: WasBoardApp
Type: files; Name: "{app}\renewal*"; Check: WasBoardApp
; The texts of the board app alone, which this one takes the place of.
Type: files; Name: "{app}\LICENSE.txt"
Type: files; Name: "{app}\NOTICES.txt"

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\Falkonda.exe"; Comment: "Design circuit boards, the cases around them and any other part"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\Falkonda.exe"; Tasks: desktop; Check: IconIsWanted

; In the list "Open with" always, whatever was chosen: the program offers to show the other half when such a file is opened.
; KiCad keeps its files unless the user chose otherwise. Who opened them before is written down, and gets them back in [Code].
#define Kind(Ending, Words, Task) \
  'Root: HKA; Subkey: "Software\Classes\Falkonda.' + Ending + '"; ValueType: string; ValueData: "' + Words + '"; Flags: uninsdeletekey' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\Falkonda.' + Ending + '\DefaultIcon"; ValueType: string; ValueData: "{app}\Falkonda.exe,0"' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\Falkonda.' + Ending + '\shell\open\command"; ValueType: string; ValueData: """{app}\Falkonda.exe"" ""%1"""' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\.' + Ending + '\OpenWithProgids"; ValueType: string; ValueName: "Falkonda.' + Ending + '"; ValueData: ""; Flags: uninsdeletevalue' + NewLine + \
  'Root: HKA; Subkey: "Software\Classes\.' + Ending + '"; ValueType: string; ValueData: "Falkonda.' + Ending + '"; Tasks: ' + Task + '; Check: FilesAreWanted(''' + Ending + ''')'

[Registry]
#emit Kind("kicad_pro", "KiCad project", "files")
#emit Kind("kicad_sch", "KiCad schematic", "files")
#emit Kind("kicad_pcb", "KiCad board", "files")
#emit Kind("cad", "Falkonda part", "parts")
#emit Kind("step", "STEP model", "parts")
#emit Kind("stp", "STEP model", "parts")

[UninstallDelete]
; What the program keeps here to renew itself, see `ecad-renew`.
Type: filesandordirs; Name: "{app}\next"
Type: filesandordirs; Name: "{app}\before"
Type: filesandordirs; Name: "{app}\before.new"
Type: files; Name: "{app}\renewal*"
Type: files; Name: "{app}\news.json"
; What was chosen here, if no window has read it yet.
Type: files; Name: "{app}\chosen"
Type: files; Name: "{app}\*.old"
Type: files; Name: "{app}\bin\*.old"

[Run]
Filename: "{app}\Falkonda.exe"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
; The program has started this to renew itself, and wants to be opened again.
Filename: "{app}\Falkonda.exe"; Parameters: "{code:Design}"; Flags: nowait; Check: Reopens

[Code]
{ The command `ecad` works in every terminal once its folder is in the PATH of the user. }

const
  Settings = 'Environment';
  { So long the program has to end, in quarters of a second. }
  Patience = 120;

  { What can be chosen, in the order of the page. `chosen.rs` reads the same words. }
  Parts = 0;
  Boards = 1;
  Both = 2;

  Classes = 'Software\Classes\';
  { The endings of [Registry]. }
  Endings = 'kicad_pro,kicad_sch,kicad_pcb,cad,step,stp';

var
  IsDone: Boolean;
  { An update that the program does by itself: nobody sees the questions. }
  IsUpdate: Boolean;
  UsesPage: TInputOptionWizardPage;
  { What the program is told, or nothing. }
  Chosen: String;

{ Only the app for circuit boards alone puts its licence there. That file is the last one to go, so this holds for all of [InstallDelete]. }
function WasBoardApp: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\LICENSE.txt'));
end;

{ A Falkonda with both halves is there already. Whoever has that keeps both, or what was chosen in the program. }
function HasBefore: Boolean;
begin
  Result := FileExists(AddBackslash(WizardDirValue) + 'cad-exchange.exe');
end;

{ The answer without a window: /USES=parts, boards or both. }
function Given: Integer;
var
  Said: String;
begin
  Said := Lowercase(ExpandConstant('{param:USES|}'));
  Result := -1;
  if Said = 'parts' then
    Result := Parts
  else if Said = 'boards' then
    Result := Boards
  else if Said = 'both' then
    Result := Both;
end;

{ -1 as long as nothing is chosen. }
function Answer: Integer;
begin
  Result := UsesPage.SelectedValueIndex;
end;

function HasBoards: Boolean;
begin
  Result := Answer <> Parts;
end;

function HasParts: Boolean;
begin
  Result := Answer <> Boards;
end;

{ Nothing is chosen beforehand, and it goes on only with an answer. }
procedure Picked(Sender: TObject);
begin
  WizardForm.NextButton.Enabled := Answer >= 0;
end;

procedure InitializeWizard;
begin
  UsesPage := CreateInputOptionPage(wpSelectDir, 'What do you want to make?', 'Falkonda then shows only what you need for that.',
    'You can add the other one at any time in the program, without another download.', True, False);
  UsesPage.Add('3D parts (CAD): models, assemblies, drawings and 3D prints');
  UsesPage.Add('Circuit boards (ECAD): schematics, layouts and files for the factory');
  UsesPage.Add('Both: a board and the case around it');
  if Given >= 0 then
    UsesPage.SelectedValueIndex := Given;
  UsesPage.CheckListBox.OnClickCheck := @Picked;
end;

function ShouldSkipPage(Page: Integer): Boolean;
begin
  Result := (Page = UsesPage.ID) and (HasBefore or WizardSilent);
end;

procedure CurPageChanged(Page: Integer);
begin
  if Page = UsesPage.ID then
    Picked(nil);
end;

function NextButtonClick(Page: Integer): Boolean;
begin
  Result := (Page <> UsesPage.ID) or WizardSilent or (Answer >= 0);
end;

{ Before anything is replaced, as what is there says who installs this. }
procedure Decide;
begin
  IsUpdate := WizardSilent and HasBefore;
  case Answer of
    Parts: Chosen := 'parts';
    Boards: Chosen := 'boards';
    Both: Chosen := 'both';
  else
    { A new version of this program. }
    if HasBefore then
      Chosen := 'before'
    { The app for circuit boards alone renews itself to this one. }
    else if WasBoardApp then
      Chosen := 'boards';
    { Else the program asks at its first start. }
  end;
end;

{ The program that a double click opens now. }
function Opener(Ending: String): String;
begin
  if not RegQueryStringValue(HKA, Classes + '.' + Ending, '', Result) then
    Result := '';
end;

{ Whoever gave the files to another program since then does not want them back with every update. }
function FilesAreWanted(Ending: String): Boolean;
var
  Now: String;
begin
  Now := Opener(Ending);
  Result := not IsUpdate or (Now = 'Falkonda.' + Ending);
  if Result and (Now <> '') and (Now <> 'Falkonda.' + Ending) then
    RegWriteStringValue(HKA, Classes + 'Falkonda.' + Ending, 'Before', Now);
end;

{ The same for an icon that was thrown away. }
function IconIsWanted: Boolean;
begin
  Result := not IsUpdate or FileExists(ExpandConstant('{autodesktop}\{#Name}.lnk'));
end;

{ For the first window, which takes the file away. An answer that still waits there is not replaced by an update. }
procedure Tell;
var
  Path: String;
begin
  Path := ExpandConstant('{app}\chosen');
  if (Chosen <> '') and ((Chosen <> 'before') or not FileExists(Path)) then
    SaveStringToFile(Path, Chosen, False);
end;

function Reopens: Boolean;
begin
  Result := ExpandConstant('{param:REOPEN|0}') = '1';
end;

{ The design that was open, as an argument. }
function Design(Param: String): String;
begin
  Result := ExpandConstant('{param:OPEN|}');
  if Result <> '' then
    Result := '"' + Result + '"';
end;

{ A program that runs cannot be written to. }
function IsFree(Path: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := True;
  if not FileExists(Path) then
    exit;
  try
    Stream := TFileStream.Create(Path, fmOpenReadWrite or fmShareExclusive);
    Stream.Free;
  except
    Result := False;
  end;
end;

{ What is open stays behind half removed, so it has to be closed first. }
function InitializeUninstall: Boolean;
var
  Own: String;
  I: Integer;
begin
  Own := ExpandConstant('{app}\');
  Result := False;
  repeat
    { It may just have been closed. }
    for I := 1 to 8 do
    begin
      Result := IsFree(Own + 'Falkonda.exe') and IsFree(Own + 'cad-exchange.exe') and IsFree(Own + 'bin\ecad.exe');
      if Result then
        exit;
      Sleep(250);
    end;
  until SuppressibleMsgBox('{#Name} is still open. Save your work and close it, then press Retry.', mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY;
end;

{ The program and the command that asked for this are still about to end. }
function InitializeSetup: Boolean;
var
  Own: String;
  I: Integer;
begin
  Result := True;
  Own := ExpandConstant('{param:RENEW|}');
  if Own = '' then
    exit;
  for I := 1 to Patience do
  begin
    if IsFree(Own) and IsFree(ExtractFilePath(Own) + 'bin\ecad.exe') then
      exit;
    Sleep(250);
  end;
end;

{ Nobody should stand without the program because a new version could not be put in place. }
procedure DeinitializeSetup;
var
  Own: String;
  Code: Integer;
begin
  Own := ExpandConstant('{param:RENEW|}');
  if (Own <> '') and Reopens and not IsDone and FileExists(Own) then
    Exec(Own, Design(''), '', SW_SHOW, ewNoWait, Code);
end;

function Folder: String;
begin
  Result := ExpandConstant('{app}\bin');
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Path: String;
begin
  if Step = ssDone then
    IsDone := True;
  if Step = ssInstall then
    Decide;
  if Step <> ssPostInstall then
    exit;
  Tell;
  if not RegQueryStringValue(HKCU, Settings, 'Path', Path) then
  begin
    { It is there and cannot be read: better without the command than without all the others. }
    if RegValueExists(HKCU, Settings, 'Path') then
      exit;
    Path := '';
  end;
  if Pos(';' + Lowercase(Folder) + ';', ';' + Lowercase(Path) + ';') > 0 then
    exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKCU, Settings, 'Path', Path + Folder);
end;

{ The files go back to whoever opened them before, unless somebody else has them by now. An empty value would hide
  what the whole computer opens them with. }
procedure GiveBack(Ending: String);
var
  Before: String;
begin
  if Opener(Ending) <> 'Falkonda.' + Ending then
    exit;
  if RegQueryStringValue(HKA, Classes + 'Falkonda.' + Ending, 'Before', Before) and RegKeyExists(HKCR, Before) then
    RegWriteStringValue(HKA, Classes + '.' + Ending, '', Before)
  else
    RegDeleteValue(HKA, Classes + '.' + Ending, '');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Path: String;
  All: String;
  At: Integer;
begin
  if Step <> usUninstall then
    exit;
  All := Endings + ',';
  while All <> '' do
  begin
    At := Pos(',', All);
    GiveBack(Copy(All, 1, At - 1));
    Delete(All, 1, At);
  end;
  if not RegQueryStringValue(HKCU, Settings, 'Path', Path) then
    exit;
  At := Pos(';' + Lowercase(Folder) + ';', ';' + Lowercase(Path) + ';');
  if At = 0 then
    exit;
  Delete(Path, At, Length(Folder) + 1);
  { It was the last one. }
  if (At > 1) and (At > Length(Path)) then
    Delete(Path, Length(Path), 1);
  RegWriteExpandStringValue(HKCU, Settings, 'Path', Path);
end;
