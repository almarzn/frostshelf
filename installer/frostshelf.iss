; Per-user installer for Frostshelf: no admin rights needed.
; Installs to %LOCALAPPDATA%\Programs\Frostshelf with a Start menu entry and an uninstaller.
; Build:  ISCC.exe /DAppVersion=0.1.0 installer\frostshelf.iss   (after `cargo build --release`)

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\frostshelf.exe"
#endif

[Setup]
AppId={{8F3C2A51-6B7E-4E2D-9A41-3C5F1B7D2E90}
AppName=Frostshelf
AppVersion={#AppVersion}
AppVerName=Frostshelf {#AppVersion}
AppPublisher=almarzn
AppPublisherURL=https://github.com/almarzn/frostshelf
AppSupportURL=https://github.com/almarzn/frostshelf/issues
DefaultDirName={autopf}\Frostshelf
DefaultGroupName=Frostshelf
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Frostshelf-Setup-{#AppVersion}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\frostshelf.exe
UninstallDisplayName=Frostshelf
LicenseFile=..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Frostshelf"; Filename: "{app}\frostshelf.exe"
Name: "{autodesktop}\Frostshelf"; Filename: "{app}\frostshelf.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\frostshelf.exe"; Description: "{cm:LaunchProgram,Frostshelf}"; Flags: nowait postinstall skipifsilent
