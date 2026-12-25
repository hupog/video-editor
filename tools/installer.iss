#ifndef Version
  #error Pass /DVersion=x.y.z
#endif
#ifndef Source
  #error Pass /DSource=folder with the packaged program
#endif

[Setup]
AppId={{6F0C9B0E-6E0B-4E0B-9B57-2F2A6C1D7E41}
AppName={cm:ProgramTitle}
AppVersion={#Version}
AppVerName={cm:ProgramTitle} {#Version}
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Video Editor
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputBaseFilename=video-editor-v{#Version}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
UninstallDisplayIcon={app}\video-editor-desktop.exe
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.ProgramTitle=Video Editor
es.ProgramTitle=Editor de vídeo

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\{cm:ProgramTitle}"; Filename: "{app}\video-editor-desktop.exe"
Name: "{autodesktop}\{cm:ProgramTitle}"; Filename: "{app}\video-editor-desktop.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\video-editor-desktop.exe"; Description: "{cm:LaunchProgram,{cm:ProgramTitle}}"; Flags: nowait postinstall skipifsilent
