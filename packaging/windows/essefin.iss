; Inno Setup script for the esseFiN installer.
; Built by the release workflow:  iscc /DAppVersion=0.1.0 packaging\windows\essefin.iss
;
; Installs for the current user only, with no administrator prompt.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
; What the file is called: "latest" for the newest build of main.
#ifndef FileVersion
  #define FileVersion AppVersion
#endif
; Windows also wants the version as plain numbers: 0.1.0-beta is 0.1.0 there.
#define Hyphen Pos("-", AppVersion)
#define AppNumbers Hyphen > 0 ? Copy(AppVersion, 1, Hyphen - 1) : AppVersion
; The same name the app gives itself (APP_IDENTITY in src/main.rs), so its
; window belongs to these shortcuts on the taskbar and in the media controls.
#define AppIdentity "io.github.essefin-rs.essefin"

[Setup]
AppId={{F5FA147E-2D1C-4502-B19E-9B189219E39D}
AppName=esseFiN
AppVersion={#AppVersion}
AppPublisher=esseFiN contributors
AppPublisherURL=https://github.com/esseFiN-rs/esseFiN-desktop
DefaultDirName={localappdata}\Programs\essefin
DefaultGroupName=esseFiN
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE
SetupIconFile=essefin.ico
; Drawn by packaging/make-icons.sh, for normal and high-resolution screens.
WizardImageFile=wizard-202.bmp,wizard-404.bmp
WizardSmallImageFile=wizard-small-58.bmp,wizard-small-116.bmp
; What the setup program itself says in its Properties.
VersionInfoVersion={#AppNumbers}
; The list of installed apps has a column for the version, so the name there is
; just the name.
UninstallDisplayName=esseFiN
UninstallDisplayIcon={app}\essefin.exe
OutputDir=..\..\dist
OutputBaseFilename=essefin-{#FileVersion}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\..\target\release\essefin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\licenses.txt"; DestDir: "{app}"; Flags: ignoreversion
; Made by packaging/third-party.py.
Source: "..\..\target\release\third-party-licenses.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; Their icon is the program's own.
Name: "{autoprograms}\esseFiN"; Filename: "{app}\essefin.exe"; AppUserModelID: "{#AppIdentity}"
Name: "{autodesktop}\esseFiN"; Filename: "{app}\essefin.exe"; AppUserModelID: "{#AppIdentity}"; Tasks: desktopicon

[Run]
Filename: "{app}\essefin.exe"; Description: "Start esseFiN"; Flags: nowait postinstall skipifsilent
