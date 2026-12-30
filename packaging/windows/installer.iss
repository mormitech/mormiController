; The Windows installer (Inno Setup 6):
;   ISCC /DVersion=0.1.0 packaging\windows\installer.iss
; Installs for the current user, no admin rights needed. The file is ASCII on purpose.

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
PrivilegesRequired=lowest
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

[Registry]
; the same value as "Start at login" in the tray menu (src/tray.rs)
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "mormiController"; ValueData: """{app}\mormicontroller.exe"""; Tasks: autostart
; and take it away on uninstall, whoever wrote it
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "mormiController"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\mormicontroller.exe"; Description: "{cm:LaunchProgram,mormiController}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im mormicontroller.exe"; Flags: runhidden; RunOnceId: "stop"

[Code]
{ it has no window to close, so an update stops the running program itself }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im mormicontroller.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
