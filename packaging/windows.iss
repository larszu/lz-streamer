[Setup]
AppId=de.larszumpe.lz-streamer
AppName=LZ Streamer
AppVersion={#Version}
DefaultDirName={autopf}\LZ Streamer
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=..\target\desktop
OutputBaseFilename=lz-streamer-{#Version}-windows-x64-setup
Compression=lzma2
WizardStyle=modern
UninstallDisplayIcon={app}\lz-streamer.exe
InfoBeforeFile=WINDOWS-LIESMICH.txt

[Files]
Source: "..\target\release\avmenc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\avmdec.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\AVM-*.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\lz-streamer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "WINDOWS-LIESMICH.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\LZ Streamer"; Filename: "{app}\lz-streamer.exe"
