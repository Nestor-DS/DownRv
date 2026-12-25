; Script Inno Setup 6+ para generar instalador Windows 10/11 x64 de downRv
; Compilar tras ejecutar `cargo build --release` y colocar yt-dlp.exe + ffmpeg.exe en .\resources\

#define MyAppName "downRv"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "downRv Engineering"
#define MyAppExeName "downrv.exe"

[Setup]
AppId={{8F9D4F8E-4A21-4E53-9B27-7D9C61C58E10}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=downRv_Setup_v{#MyAppVersion}_win64
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\assets\icon.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\resources\yt-dlp.exe"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\resources\ffmpeg.exe"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\resources\ffprobe.exe"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\assets\legal_notice.txt"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "..\assets\icon.ico"; DestDir: "{app}\assets"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\assets\icon.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\assets\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
