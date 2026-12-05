; mimic - instalador (Inno Setup 6). Lo arma construir.bat; no hace falta abrirlo a mano.
#define AppName "mimic"
#define AppVersion "0.2.0"

[Setup]
AppId={{7C1E0B6A-3F2D-4B8E-9C61-6D5A2E1F0A11}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=mim
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
ShowLanguageDialog=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=mimic-setup
SetupIconFile=..\assets\mimic.ico
UninstallDisplayIcon={app}\mimic.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.Opciones=Options:
es.Opciones=Opciones:
en.TareaInicio=Start mimic with Windows
es.TareaInicio=Iniciar mimic con Windows
en.TareaOtd=Install the OpenTabletDriver plugin (if you use it)
es.TareaOtd=Instalar el plugin para OpenTabletDriver (si lo usas)
en.TareaEscritorio=Desktop shortcut
es.TareaEscritorio=Acceso directo en el escritorio
en.AbrirAhora=Open mimic now
es.AbrirAhora=Abrir mimic ahora

[Tasks]
Name: "inicio"; Description: "{cm:TareaInicio}"; GroupDescription: "{cm:Opciones}"
Name: "otd"; Description: "{cm:TareaOtd}"; GroupDescription: "{cm:Opciones}"; Check: OtdInstalado
Name: "escritorio"; Description: "{cm:TareaEscritorio}"; GroupDescription: "{cm:Opciones}"; Flags: unchecked

[InstallDelete]
; Restos de la versión en Python (0.1)
Type: filesandordirs; Name: "{app}\_internal"

[Files]
Source: "..\dist\mimic\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\mimic"; Filename: "{app}\mimic.exe"
Name: "{autodesktop}\mimic"; Filename: "{app}\mimic.exe"; Tasks: escritorio

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "mimic"; ValueData: """{app}\mimic.exe"""; Tasks: inicio; Flags: uninsdeletevalue

[Run]
Filename: "{app}\instalar-plugin-otd.bat"; Parameters: "/silencioso"; Flags: runhidden waituntilterminated; Tasks: otd
Filename: "{app}\mimic.exe"; Description: "{cm:AbrirAhora}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill"; Parameters: "/im mimic.exe /f"; Flags: runhidden; RunOnceId: "CerrarMimic"

[Code]
function OtdInstalado(): Boolean;
begin
  Result := DirExists(ExpandConstant('{localappdata}\OpenTabletDriver'));
end;
