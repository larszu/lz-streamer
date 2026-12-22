; LZ Streamer für Windows: Installation ohne Administratorrechte in den Benutzerordner,
; GStreamer (ohne GPL-Teile) ist enthalten. Quelle der Dateien: target\windows-app (release-windows.yml).
[Setup]
AppId=de.larszumpe.lz-streamer
AppName=LZ Streamer
AppVersion={#Version}
AppPublisher=Lars Zumpe Medienproduktion
AppPublisherURL=https://streamer.zumpelars.de/
DefaultDirName={autopf}\LZ Streamer
DefaultGroupName=LZ Streamer
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DisableProgramGroupPage=yes
DisableDirPage=auto
OutputDir=..\target\desktop
OutputBaseFilename=lz-streamer-{#Version}-windows-x64-setup
SetupIconFile=icon\lz-streamer.ico
UninstallDisplayIcon={app}\LZ Streamer.exe
UninstallDisplayName=LZ Streamer
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\windows-app\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\LZ Streamer"; Filename: "{app}\LZ Streamer.exe"
Name: "{autodesktop}\LZ Streamer"; Filename: "{app}\LZ Streamer.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LZ Streamer.exe"; Description: "{cm:LaunchProgram,LZ Streamer}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /T /IM lz-streamer.exe"; Flags: runhidden; RunOnceId: "StopService"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM ""LZ Streamer.exe"""; Flags: runhidden; RunOnceId: "StopLauncher"

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\lz-streamer\gst-registry-*.bin"
