; 拾页阅读（Shiye Reader）安装包脚本 —— Inno Setup 6
; 用法（在仓库根目录）：
;   ISCC.exe /DMyAppVersion=1.0.1 installer\ReaderApp.iss
; 可选覆盖：
;   /DMySourceDir=..\dist\ReaderApp-win-x64
;   /DMyOutputDir=..\dist

#ifndef MyAppVersion
  #define MyAppVersion "1.0.1"
#endif
#ifndef MySourceDir
  #define MySourceDir "..\dist\ReaderApp-win-x64"
#endif
#ifndef MyOutputDir
  #define MyOutputDir "..\dist"
#endif
#ifndef MyLicenseFile
  #define MyLicenseFile "..\LICENSE"
#endif
#ifndef MyIconFile
  #define MyIconFile "..\ReaderApp\Assets\AppIcon.ico"
#endif

#define MyAppName "拾页阅读"
#define MyAppExeName "ReaderApp.exe"
#define MyAppPublisher "拾页阅读"
#define MyAppURL "https://github.com/fguyfguiyytu/ReaderApp"

[Setup]
AppId={{7B2E9C4A-1D3F-4A86-9E57-C80B4F6D2A13}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\ShiyeReader
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
LicenseFile={#MyLicenseFile}
OutputDir={#MyOutputDir}
OutputBaseFilename=ReaderApp-Setup-x64-{#MyAppVersion}
SetupIconFile={#MyIconFile}
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} {#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline dialog
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#MyAppVersion}.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} 安装程序
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}

[Languages]
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "removedata"; Description: "卸载时一并删除书籍、进度与设置数据"; GroupDescription: "卸载选项"; Flags: unchecked

[Files]
Source: "{#MySourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Comment: "Windows 桌面 EPUB 阅读器"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; 卸载前强制结束正在运行的实例，避免文件被占用导致残留
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#MyAppExeName} /T"; Flags: runhidden; RunOnceId: "KillApp"

[UninstallDelete]
Type: files; Name: "{app}\installer-version.txt"
Type: filesandordirs; Name: "{localappdata}\ReaderApp"; Tasks: removedata

[Code]
function AppRunning(): Boolean;
var
  ResultCode: Integer;
  TempFile: String;
  Lines: TArrayOfString;
begin
  Result := False;
  TempFile := ExpandConstant('{tmp}\readerapp-tasklist.txt');
  if FileExists(TempFile) then
    DeleteFile(TempFile);
  if Exec(ExpandConstant('{cmd}'),
          '/C tasklist /FI "IMAGENAME eq {#MyAppExeName}" /NH > "' + TempFile + '"',
          '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    if LoadStringsFromFile(TempFile, Lines) and (GetArrayLength(Lines) > 0) then
      Result := Pos('{#MyAppExeName}', Lines[0]) > 0;
  end;
  if FileExists(TempFile) then
    DeleteFile(TempFile);
end;

procedure KillApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#MyAppExeName} /T',
       '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(1200);
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
  if AppRunning() then
  begin
    if MsgBox('检测到「{#MyAppName}」正在运行。' + #13#10#13#10 +
              '继续安装需要先关闭它，是否自动关闭后继续？',
              mbConfirmation, MB_YESNO) = IDYES then
      KillApp()
    else
      Result := False;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  { 结束运行中的实例由 [UninstallRun] 完成；这里只做日志 }
  if CurUninstallStep = usPostUninstall then
    ;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    { 记录安装版本，便于排查 }
    SaveStringToFile(ExpandConstant('{app}\installer-version.txt'),
                     '{#MyAppVersion}', False);
  end;
end;
