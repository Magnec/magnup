; One-off test installer: a single setup.exe, for the current user, no administrator needed.
; iscc /DAppVersion=5.3.0 /DSource=<bundle folder> /DOut=<folder> setup.iss
[Setup]
AppId={{907EA9FF-747B-4BB7-8C3C-26CB5F59F9BF}
AppName=Magnup
AppVersion={#AppVersion}
AppPublisher=Magnec
AppPublisherURL=https://magnup.com
DefaultDirName={autopf}\Magnup
DefaultGroupName=Magnup
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#Out}
OutputBaseFilename=Magnup-{#AppVersion}-setup
SetupIconFile=..\..\app\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\magnup.exe
UninstallDisplayName=Magnup
VersionInfoVersion={#AppVersion}
VersionInfoCompany=Magnec
VersionInfoProductName=Magnup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=force

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{autoprograms}\Magnup"; Filename: "{app}\magnup.exe"; AppUserModelID: "Magnec.Magnup"
Name: "{autodesktop}\Magnup"; Filename: "{app}\magnup.exe"; Tasks: desktopicon; AppUserModelID: "Magnec.Magnup"

[Run]
Filename: "{app}\magnup.exe"; Description: "{cm:LaunchProgram,Magnup}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/im magnup.exe /f"; Flags: runhidden; RunOnceId: "StopMagnup"
