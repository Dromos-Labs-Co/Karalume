; Karalume installer (Inno Setup 6). Build with scripts\package.ps1, which
; passes the version from Cargo.toml as /DAppVersion=x.y.z.
;
; Updates: every version shares the same AppId, so running a newer setup
; installs over the existing copy in the same folder, keeps the user's
; choices (shortcuts, start with Windows) and closes Karalume if it's open.
; Karalume downloads new setups itself (src/update.rs) and runs them with
; /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS [/RELAUNCH=1].
; Settings and the lyrics cache live in %APPDATA%\Karalume and are kept.

#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=x.y.z karalume.iss
#endif
; Where karalume.exe was built (package.ps1 passes /DExeDir=...).
#ifndef ExeDir
  #define ExeDir "..\target\release"
#endif

[Setup]
AppId={{FC7F758B-7BF3-4F9E-9C5C-32AB84D22463}
AppName=Karalume
AppVersion={#AppVersion}
AppVerName=Karalume {#AppVersion}
AppPublisher=Dromos Labs
AppPublisherURL=https://github.com/Dromos-Labs-Co
AppSupportURL=https://github.com/Dromos-Labs-Co/Karalume/issues
AppUpdatesURL=https://github.com/Dromos-Labs-Co/Karalume/releases
AppCopyright=© 2026 Zntoff & Dromos Labs
; Per-user install: no administrator prompt, installs to %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Karalume
DefaultGroupName=Karalume
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableWelcomePage=no
UsePreviousAppDir=yes
UsePreviousTasks=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no
OutputDir=..\dist
OutputBaseFilename=Karalume-v{#AppVersion}-setup
SetupIconFile=..\assets\karalume.ico
UninstallDisplayIcon={app}\karalume.exe
UninstallDisplayName=Karalume
WizardStyle=modern
WizardImageFile=wizard-1x.bmp,wizard-2x.bmp
WizardSmallImageFile=wizard-small-1x.bmp,wizard-small-2x.bmp
Compression=lzma2/max
SolidCompression=yes
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany=Dromos Labs
VersionInfoDescription=Karalume Setup
VersionInfoProductName=Karalume
VersionInfoProductVersion={#AppVersion}
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.StartWithWindows=Start Karalume when Windows starts
es.StartWithWindows=Iniciar Karalume al encender Windows
en.Startup=Startup:
es.Startup=Inicio:
en.WelcomeExtra=Karalume shows synced, karaoke-style lyrics for whatever is playing on your PC.%n%nIf an older version is installed, it will be updated in place and your settings are kept.
es.WelcomeExtra=Karalume muestra la letra sincronizada, estilo karaoke, de lo que suene en tu PC.%n%nSi ya tienes una versión instalada, se actualizará en su lugar y conservarás tus ajustes.
en.FinishedExtra=A quick guide opens the first time you run Karalume. You can see it again any time with F1.
es.FinishedExtra=La primera vez que abras Karalume verás una guía rápida. Puedes volver a verla cuando quieras con F1.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startup"; Description: "{cm:StartWithWindows}"; GroupDescription: "{cm:Startup}"; Flags: unchecked

[InstallDelete]
; A copied-in portable marker would send settings to the install folder.
Type: files; Name: "{app}\portable.txt"

[Files]
Source: "{#ExeDir}\karalume.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Karalume"; Filename: "{app}\karalume.exe"
Name: "{autodesktop}\Karalume"; Filename: "{app}\karalume.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Karalume"; ValueData: """{app}\karalume.exe"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\karalume.exe"; Description: "{cm:LaunchProgram,Karalume}"; Flags: nowait postinstall skipifsilent
; Updates from inside the app run silently with /RELAUNCH=1: open Karalume again afterwards.
Filename: "{app}\karalume.exe"; Flags: nowait; Check: ShouldRelaunch

[UninstallRun]
; Close the installed Karalume before removing it (portable copies elsewhere keep running).
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -Command ""Get-Process karalume -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{app}\karalume.exe' } | Stop-Process -Force"""; Flags: runhidden; RunOnceId: "CloseKaralume"

[Code]
function ShouldRelaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

procedure InitializeWizard;
begin
  WizardForm.WelcomeLabel2.Caption := CustomMessage('WelcomeExtra');
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpFinished then
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 + CustomMessage('FinishedExtra');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // Unticking "start with Windows" on an update removes the old entry.
  if (CurStep = ssPostInstall) and not WizardIsTaskSelected('startup') then
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Karalume');
end;
