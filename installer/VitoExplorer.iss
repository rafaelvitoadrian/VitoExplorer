#ifndef Version
  #error Pass the workspace version using /DVersion
#endif
[Setup]
AppId={{7D486AE2-09A2-4339-9B8A-A5D9774C3504}
AppName=VitoExplorer VE
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\VitoExplorer VE
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=VitoExplorer-VE-Setup-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\VitoExplorer.exe

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\vito-explorer.exe"; DestDir: "{app}"; DestName: "VitoExplorer.exe"; Flags: ignoreversion

Source: "..\licenses\dotnet-wcf-MIT.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\VitoExplorer VE"; Filename: "{app}\VitoExplorer.exe"

[Code]
function InitializeSetup(): Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\mqrt.dll'));
  if not Result then
    MsgBox('Aktifkan Microsoft Message Queuing (MSMQ) di Windows sebelum memasang VitoExplorer VE.', mbError, MB_OK);
end;
