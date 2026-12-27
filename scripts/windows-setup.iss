; The Windows installer, built by scripts/bundle-windows.sh with Inno Setup:
;
;   iscc /DVersion=<version> /DArch=<arch> /DBinary=<vortex.exe> /O<out-dir> scripts/windows-setup.iss
;
; It installs for the current user only, into %LOCALAPPDATA%\Programs\Vortex:
; the in-app updater replaces vortex.exe in place, so the folder must be one
; the user can write to without elevation.

[Setup]
; Never change the AppId: it is how a newer setup finds and replaces an
; installed Vortex instead of installing a second copy.
AppId={{6B1C2E57-9A3D-4F1E-8C5B-2D7A9E4F0B13}
AppName=Vortex
AppVersion={#Version}
AppPublisher=Vortex
AppPublisherURL=https://github.com/BatuhanAksoyy/vortex
DefaultDirName={localappdata}\Programs\Vortex
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17134
LicenseFile=..\LICENSE
SetupIconFile=..\assets\windows\Vortex.ico
UninstallDisplayIcon={app}\vortex.exe
OutputBaseFilename=Vortex-{#Version}-windows-{#Arch}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Vortex"; Filename: "{app}\vortex.exe"; AppUserModelID: "io.github.batuhanaksoyy.vortex"
Name: "{autodesktop}\Vortex"; Filename: "{app}\vortex.exe"; AppUserModelID: "io.github.batuhanaksoyy.vortex"; Tasks: desktopicon

[Run]
Filename: "{app}\vortex.exe"; Description: "{cm:LaunchProgram,Vortex}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What an in-app update leaves next to the program (vortex_update::tidy).
Type: filesandordirs; Name: "{app}\.vortex-update-*"
