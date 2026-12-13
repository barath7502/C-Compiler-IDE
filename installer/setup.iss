
#define AppName "C Compiler"
#define AppVersion "1.0.0"
#define AppPublisher "BGM Developed"
#define AppExeName "rust-ide.exe"

[Setup]
AppId={{B3F72C8A-7D42-4D8E-9A31-2C5E8F6A102B}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}

DefaultDirName={autopf}\C Compiler
DefaultGroupName=C Compiler
UsePreviousAppDir=no

OutputDir=..\dist
OutputBaseFilename=C_Compiler-Setup

UninstallDisplayIcon={app}\{#AppExeName}

Compression=lzma2
SolidCompression=yes
WizardStyle=modern

PrivilegesRequired=admin
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\C Compiler"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\C Compiler"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch C Compiler"; Flags: postinstall nowait skipifsilent
