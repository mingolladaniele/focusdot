; Per-user installer for focusdot, built by scripts/build-installer.ps1 (Inno Setup 6).
; No admin rights: installs to %LOCALAPPDATA%\Programs\focusdot, adds a Start menu shortcut that
; carries the toast AppUserModelID and an uninstall entry in Settings > Apps.
; Data in %APPDATA%\com.focusdot.desktop\FocusDot is never touched, on install or uninstall.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{892D5823-F546-49F5-A9B6-0BE8DE89512C}
AppName=focusdot
AppVersion={#AppVersion}
AppVerName=focusdot {#AppVersion}
AppPublisher=Daniele Mingolla
AppPublisherURL=https://github.com/mingolladaniele/focusdot
DefaultDirName={autopf}\focusdot
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\target\installer
OutputBaseFilename=focusdot-setup-{#AppVersion}
SetupIconFile=..\resources\icon.ico
UninstallDisplayIcon={app}\focusdot.exe
UninstallDisplayName=focusdot
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Files]
Source: "..\target\release\focusdot.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\resources\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\focusdot"; Filename: "{app}\focusdot.exe"; WorkingDir: "{app}"; Comment: "Tray Pomodoro timer"; AppUserModelID: "com.focusdot.desktop"

[Run]
Filename: "{app}\focusdot.exe"; Description: "Start focusdot now"; Flags: nowait postinstall

[Code]
const
  WM_CLOSE = $0010;
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  AumidKey = 'Software\Classes\AppUserModelId\com.focusdot.desktop';
  TrayClass = 'FocusdotTray';

{ Asks the running focusdot (any install) to quit: its tray window saves and exits on WM_CLOSE. }
procedure CloseFocusdot();
var
  Wnd: HWND;
  I: Integer;
begin
  Wnd := FindWindowByClassName(TrayClass);
  if Wnd = 0 then
    Exit;
  PostMessage(Wnd, WM_CLOSE, 0, 0);
  for I := 1 to 50 do
  begin
    Sleep(100);
    if FindWindowByClassName(TrayClass) = 0 then
      Break;
  end;
  Sleep(300);
end;

{ Removes the 0.2.0 script install (%LOCALAPPDATA%\Programs\focusdot-rs): only its own files. }
procedure RemoveScriptInstall();
var
  Dir: String;
begin
  Dir := ExpandConstant('{localappdata}\Programs\focusdot-rs');
  if not DirExists(Dir) then
    Exit;
  DeleteFile(Dir + '\focusdot.exe');
  DeleteFile(Dir + '\icon.ico');
  DeleteFile(Dir + '\previous-run.txt');
  RemoveDir(Dir);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseFocusdot();
  RemoveScriptInstall();
  Result := '';
end;

{ "Launch at startup" belongs to the app: keep the user's choice and point an existing Run value
  at the new exe, in the format the app writes ("<exe> "). }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Current: String;
begin
  if (CurStep = ssPostInstall) and RegQueryStringValue(HKCU, RunKey, 'focusdot', Current) then
    RegWriteStringValue(HKCU, RunKey, 'focusdot', ExpandConstant('{app}\focusdot.exe') + ' ');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    CloseFocusdot();
    RegDeleteValue(HKCU, RunKey, 'focusdot');
    RegDeleteValue(HKCU, ApprovedKey, 'focusdot');
    RegDeleteKeyIncludingSubkeys(HKCU, AumidKey);
  end;
end;
