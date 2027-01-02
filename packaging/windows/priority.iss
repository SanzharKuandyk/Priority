; Per-user Windows installer for Priority.
; Installs only under %LOCALAPPDATA%\Programs\Priority (no admin/UAC required)
; and never modifies tracking data in %LOCALAPPDATA%\Priority.

#ifndef AppVersion
  #define AppVersion "0.3.2"
#endif

#ifndef BinaryPath
  #define BinaryPath "..\..\target\release\priority.exe"
#endif

#ifndef OutputDir
  #define OutputDir "..\..\target\dist"
#endif

[Setup]
AppId={{6D9B2C3E-7A41-4E9F-9B62-1C8E4F7A2D15}}
AppName=Priority
AppVersion={#AppVersion}
AppVerName=Priority {#AppVersion}
AppPublisher=SanzharKuandyk
AppPublisherURL=https://github.com/SanzharKuandyk/Priority
AppSupportURL=https://github.com/SanzharKuandyk/Priority/issues
AppUpdatesURL=https://github.com/SanzharKuandyk/Priority/releases
DefaultDirName={autopf}\Priority
DefaultGroupName=Priority
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir={#OutputDir}
OutputBaseFilename=Priority-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\priority.ico
LicenseFile=..\..\LICENSE
UninstallDisplayIcon={app}\priority.exe
UninstallDisplayName=Priority
CloseApplications=yes
CloseApplicationsFilter=priority.exe
RestartApplications=no
ChangesAssociations=no
DisableWelcomePage=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start Priority background tracker when signing in to Windows"; GroupDescription: "Startup:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Priority"; Filename: "{app}\priority.exe"
Name: "{autodesktop}\Priority"; Filename: "{app}\priority.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "PriorityTracker"; ValueData: """{app}\priority.exe"" --daemon"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\priority.exe"; Description: "{cm:LaunchProgram,Priority}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\priority.exe"; Flags: nowait skipifnotsilent; Check: ShouldReopenUiAfterSilentUpdate
Filename: "{app}\priority.exe"; Parameters: "--daemon"; Flags: nowait skipifnotsilent; Check: ShouldLaunchDaemonAfterSilentUpdate

[Code]
function HasSwitch(const SwitchName: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), SwitchName) = 0 then
    begin
      Result := True;
      Exit;
    end;
  end;
end;

function ShouldReopenUiAfterSilentUpdate: Boolean;
begin
  Result := HasSwitch('/REOPENUI');
end;

function ShouldLaunchDaemonAfterSilentUpdate: Boolean;
begin
  Result := HasSwitch('/LAUNCHAFTERUPDATE') and (not HasSwitch('/REOPENUI'));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExePath: String;
  ResultCode: Integer;
begin
  Result := '';
  ExePath := ExpandConstant('{app}\priority.exe');
  if FileExists(ExePath) then
  begin
    Exec(ExePath, '--stop-daemon', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(350);
  end;
end;
