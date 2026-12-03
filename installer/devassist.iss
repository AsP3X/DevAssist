; Setup wizard for DevAssist: the window (devassist-gui.exe) and the terminal
; app (devassist.exe). Built with Inno Setup 6.3 or newer:
;
;   ISCC /DAppVersion=0.8.0 /DExePath=..\target\release\devassist.exe
;        /DGuiPath=..\target\release\devassist-gui.exe /DIconPath=devassist.ico
;        installer\devassist.iss
;
; installer\build.ps1 does this with the version from Cargo.toml.
;
; The wizard asks whether to install for this user only (no administrator
; rights needed) or for everyone. It adds two Start menu entries ("DevAssist"
; opens the window, "DevAssist Terminal" the terminal app), optionally a
; desktop icon for the window, and optionally puts the folder on PATH, so
; `devassist` in a terminal is the terminal app.
; The AppId must never change: it is how an update finds the old install.
; Over 0.7.0 (terminal app only) the old "DevAssist" entry is written again
; and then opens the window.

#define AppName "DevAssist"
#define AppExe "devassist.exe"
#define GuiExe "devassist-gui.exe"
#define Publisher "DevAssist"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef ExePath
  #define ExePath "..\target\release\devassist.exe"
#endif
#ifndef GuiPath
  #define GuiPath "..\target\release\devassist-gui.exe"
#endif
#ifndef IconPath
  #define IconPath "devassist.ico"
#endif

[Setup]
AppId={{1DBB2B4D-916B-47F1-821B-22FF796C63A2}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#Publisher}
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=devassist-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
SetupIconFile={#IconPath}
UninstallDisplayName={#AppName}
; The icon in Programs and Features: the window carries DevAssist's icon.
UninstallDisplayIcon={app}\{#GuiExe}
; A running window or terminal app holds its file. The wizard offers to close
; both before it copies anything, so it never stops with one file old and one
; new. It does not start them again: "Start DevAssist" below does that.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "addtopath"; Description: "Add to PATH, so devassist works in any terminal"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#GuiPath}"; DestDir: "{app}"; DestName: "{#GuiExe}"; Flags: ignoreversion
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#GuiExe}"; Comment: "Manage local GitHub repositories"
Name: "{autoprograms}\{#AppName} Terminal"; Filename: "{app}\{#AppExe}"; Comment: "Manage local GitHub repositories in the terminal"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#GuiExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#GuiExe}"; Description: "Start {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Self-update leaves the replaced program beside the new one as .old,
; .old1 ... .old9 while it still runs, and an interrupted download as
; .<pid>.new (older versions: .new). See fresh_for and clean_up_beside in
; crates/devassist-core/src/update.rs. They go with the uninstall, or the
; folder would stay. Only DevAssist's own names: the user picks the folder,
; and it may hold other files.
Type: files; Name: "{app}\devassist.exe.old*"
Type: files; Name: "{app}\devassist-gui.exe.old*"
Type: files; Name: "{app}\devassist.exe.*.new"
Type: files; Name: "{app}\devassist-gui.exe.*.new"
Type: files; Name: "{app}\devassist.exe.new"
Type: files; Name: "{app}\devassist-gui.exe.new"

[Code]
// PATH lives in the machine environment for an install for everyone, and
// in the user's own environment otherwise.

function PathRoot: Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function PathKey: String;
begin
#ifdef TestPathKey
  // Test builds edit a value under this key instead of the real PATH.
  Result := '{#TestPathKey}';
#else
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
#endif
end;

// Position of Dir as a whole entry of the semicolon-separated Paths, or 0.
function PathPos(Paths, Dir: String): Integer;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
end;

procedure AddToPath(Dir: String);
var
  Paths: String;
begin
  if not RegQueryStringValue(PathRoot, PathKey, 'Path', Paths) then
  begin
    // A PATH that exists but cannot be read is left alone: writing now
    // would replace it with this one folder.
    if RegValueExists(PathRoot, PathKey, 'Path') then
      exit;
    Paths := '';
  end;
  if PathPos(Paths, Dir) > 0 then
    exit;
  if (Paths <> '') and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(PathRoot, PathKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: String);
var
  Paths: String;
  P: Integer;
begin
  if not RegQueryStringValue(PathRoot, PathKey, 'Path', Paths) then
    exit;
  P := PathPos(Paths, Dir);
  if P = 0 then
    exit;
  // P counts in the string with a ';' put in front, so it is where the
  // entry starts in Paths itself. Take the entry and one separator out.
  Delete(Paths, P, Length(Dir) + 1);
  if (Paths <> '') and (Paths[Length(Paths)] = ';') then
    Delete(Paths, Length(Paths), 1);
  RegWriteExpandStringValue(PathRoot, PathKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
