#ifndef MyAppVersion
  #define MyAppVersion "0.3.1"
#endif

[Setup]
AppId={{8E9A7B2C-4F1D-4C3A-9D6E-1B2C3D4E5F60}
AppName=YouTube Downloader
AppVersion={#MyAppVersion}
AppVerName=YouTube Downloader {#MyAppVersion}
AppPublisher=RaihanDaiva
AppPublisherURL=https://github.com/RaihanDaiva/yt-downloader-gui
AppSupportURL=https://github.com/RaihanDaiva/yt-downloader-gui/issues
DefaultDirName={autopf}\YouTube Downloader
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputBaseFilename=yt-downloader-setup-x86_64
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\yt-downloader.exe
UninstallDisplayName=YouTube Downloader
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\yt-downloader.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\YouTube Downloader"; Filename: "{app}\yt-downloader.exe"
Name: "{autodesktop}\YouTube Downloader"; Filename: "{app}\yt-downloader.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\yt-downloader.exe"; Description: "{cm:LaunchProgram,YouTube Downloader}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\yt-downloader.exe"; Flags: nowait postinstall skipifnotsilent
