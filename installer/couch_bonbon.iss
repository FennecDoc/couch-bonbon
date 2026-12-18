; Couch Bonbon installer (Phase 9, D-040). Built by `cargo xtask installer` with Inno Setup 6:
;   ISCC /DAppVersion=0.1.0 /DSourceDir=...\dist\couch_bonbon /DOutputDir=...\dist
;        /DIconFile=...\couch_bonbon.ico installer\couch_bonbon.iss
;
; Installs for the current user only (no admin password) into
; %LOCALAPPDATA%\Programs\Couch Bonbon\. Your data is never in that folder (D-012):
;   %APPDATA%\couch_bonbon\       settings, saves, installed games, logs
;   %LOCALAPPDATA%\couch_bonbon\  unpacked copies of installed games
; Install and update never touch them; uninstall removes them only if you say so
; (or with /REMOVEDATA in a silent uninstall).
;
; The .couch file type is set and removed by the launcher itself
; (--register-filetype / --unregister-filetype, crates/couch_launcher/src/filetype.rs),
; so the registry keys live in one place.

#ifndef AppVersion
  #error AppVersion must be given: /DAppVersion=x.y.z
#endif
#ifndef SourceDir
  #error SourceDir must be given: the release bundle folder (dist\couch_bonbon)
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif
#ifndef IconFile
  #error IconFile must be given: crates\couch_launcher\assets\icon\couch_bonbon.ico
#endif

; Never change: Windows finds the existing install by it.
#define AppGuid "{E6A6429B-AE19-4E78-AF7F-0156BACE3C13}"
#define LauncherExe "couch_launcher.exe"

[Setup]
AppId={{E6A6429B-AE19-4E78-AF7F-0156BACE3C13}
AppName=Couch Bonbon
AppVersion={#AppVersion}
AppVerName=Couch Bonbon {#AppVersion}
AppPublisher=Couch Bonbon
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Couch Bonbon
VersionInfoDescription=Couch Bonbon installer
PrivilegesRequired=lowest
DefaultDirName={userpf}\Couch Bonbon
DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=couch-bonbon-setup-{#AppVersion}-windows-x64
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\{#LauncherExe}
UninstallDisplayName=Couch Bonbon
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
SetupLogging=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
WelcomeLabel2=This will install Couch Bonbon {#AppVersion} for you on this computer.%n%nYour settings, saves and games are kept if Couch Bonbon is already installed.

[Tasks]
Name: "desktopicon"; Description: "Add a shortcut to the desktop"; Flags: unchecked

[InstallDelete]
; Bundled games are replaced as a whole, so one dropped from a new version doesn't linger.
Type: filesandordirs; Name: "{app}\games"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Couch Bonbon"; Filename: "{app}\{#LauncherExe}"
Name: "{autodesktop}\Couch Bonbon"; Filename: "{app}\{#LauncherExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#LauncherExe}"; Parameters: "--register-filetype"; Flags: runhidden waituntilterminated; StatusMsg: "Setting up .couch files..."
Filename: "{app}\{#LauncherExe}"; Description: "Start Couch Bonbon now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\{#LauncherExe}"; Parameters: "--unregister-filetype"; Flags: runhidden waituntilterminated; RunOnceId: "UnregisterCouchFiles"

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#AppGuid}_is1';
  GENERIC_WRITE = $40000000;
  OPEN_EXISTING = 3;
  INVALID_HANDLE_VALUE = -1;

function CreateFile(lpFileName: String; dwDesiredAccess, dwShareMode, lpSecurityAttributes,
  dwCreationDisposition, dwFlagsAndAttributes, hTemplateFile: Integer): Integer;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseHandle(hObject: Integer): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

{ "1.10.2" -> its numbers by position (missing ones are 0); anything after '-' or '+' is ignored. }
function VersionPart(V: String; Index: Integer): Integer;
var
  I, P: Integer;
  Part: String;
begin
  P := Pos('-', V); if P > 0 then V := Copy(V, 1, P - 1);
  P := Pos('+', V); if P > 0 then V := Copy(V, 1, P - 1);
  Part := '';
  for I := 0 to Index do
  begin
    P := Pos('.', V);
    if P = 0 then
    begin
      Part := V;
      V := '';
    end
    else
    begin
      Part := Copy(V, 1, P - 1);
      V := Copy(V, P + 1, Length(V));
    end;
  end;
  Result := StrToIntDef(Part, 0);
end;

{ <0 if A is older than B, 0 if the same, >0 if newer. }
function CompareVersions(A, B: String): Integer;
var
  I: Integer;
begin
  Result := 0;
  for I := 0 to 2 do
    if Result = 0 then Result := VersionPart(A, I) - VersionPart(B, I);
end;

{ No downgrades: an older installer over a newer install says so and stops (exit code 1). }
function InitializeSetup(): Boolean;
var
  Installed: String;
begin
  Result := True;
  if RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', Installed) then
    if CompareVersions('{#AppVersion}', Installed) < 0 then
    begin
      SuppressibleMsgBox('A newer version of Couch Bonbon (' + Installed + ') is already installed.' + #13#10 +
        'This installer has version {#AppVersion}, so nothing was changed.', mbInformation, MB_OK, IDOK);
      Result := False;
    end;
end;

{ A running program can't be opened for writing. The launcher runs while any of its games do. }
function LauncherRunning(): Boolean;
var
  H: Integer;
begin
  Result := False;
  if not FileExists(ExpandConstant('{app}\{#LauncherExe}')) then Exit;
  H := CreateFile(ExpandConstant('{app}\{#LauncherExe}'), GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
  if H = INVALID_HANDLE_VALUE then
    Result := True
  else
    CloseHandle(H);
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  if LauncherRunning() then
  begin
    SuppressibleMsgBox('Couch Bonbon is running. Close it first (and any game it started), then uninstall again.',
      mbError, MB_OK, IDOK);
    Result := False;
  end;
end;

function HasSwitch(Name: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Name) = 0 then Result := True;
end;

procedure RemoveData();
begin
  DelTree(ExpandConstant('{userappdata}\couch_bonbon'), True, True, True);
  DelTree(ExpandConstant('{localappdata}\couch_bonbon'), True, True, True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usPostUninstall then Exit;
  if UninstallSilent() then
  begin
    if HasSwitch('/REMOVEDATA') then RemoveData();
  end
  else if MsgBox('Also remove your saves, settings and installed games?' + #13#10 + #13#10 +
      'This also removes them for a portable copy of Couch Bonbon on this PC. ' +
      'Choose No to keep them for next time.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    RemoveData();
end;
