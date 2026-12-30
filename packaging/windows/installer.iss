; The Windows installer (Inno Setup 6):
;   ISCC /DVersion=0.1.0 packaging\windows\installer.iss
; Installs into Program Files and registers a scheduled task that starts the program with
; administrator rights: without them Windows ignores its input while an administrator's window
; (Task Manager) is in front. The file is ASCII on purpose.

#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{B1F0A3C6-52C8-4C0D-9C55-0E7D7B7C41A9}
AppName=mormiController
AppVersion={#Version}
AppVerName=mormiController {#Version}
AppPublisher=mormitech
AppPublisherURL=https://github.com/mormitech/mormiController
AppSupportURL=https://github.com/mormitech/mormiController
DefaultDirName={autopf}\mormiController
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE
SetupIconFile=..\mormicontroller.ico
UninstallDisplayIcon={app}\mormicontroller.exe
OutputDir=..\..
OutputBaseFilename=mormiController-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: autostart; Description: "Start mormiController when I sign in"

[Files]
Source: "..\..\target\release\mormicontroller.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\mormiController"; Filename: "{app}\mormicontroller.exe"

[Run]
Filename: "{app}\mormicontroller.exe"; Parameters: "task login"; Flags: runhidden; Tasks: autostart; Check: not Updating
Filename: "{app}\mormicontroller.exe"; Parameters: "task manual"; Flags: runhidden; Tasks: not autostart; Check: not Updating
; an update from the tray menu (/update=1) keeps the choice made there, and starts again
Filename: "{app}\mormicontroller.exe"; Parameters: "task keep"; Flags: runhidden; Check: Updating
Filename: "{sys}\schtasks.exe"; Parameters: "/run /tn mormiController"; Flags: runhidden nowait; Check: Updating
Filename: "{sys}\schtasks.exe"; Parameters: "/run /tn mormiController"; Description: "{cm:LaunchProgram,mormiController}"; Flags: runhidden nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\schtasks.exe"; Parameters: "/delete /f /tn mormiController"; Flags: runhidden; RunOnceId: "task"
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im mormicontroller.exe"; Flags: runhidden; RunOnceId: "stop"

[Code]
function Updating: Boolean;
begin
  Result := ExpandConstant('{param:update|0}') = '1';
end;

{ it has no window to close, so an update stops the running program itself.
  0.1 was installed for one user only: its own uninstaller takes it away }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Old: String;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im mormicontroller.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{B1F0A3C6-52C8-4C0D-9C55-0E7D7B7C41A9}_is1', 'UninstallString', Old) then
    ExecAsOriginalUser(RemoveQuotes(Old), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
