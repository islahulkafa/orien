#ifndef MyAppVersion
  #define MyAppVersion "0.0.2-beta"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\release\orien.exe"
#endif

[Setup]
AppId={{8D6E3B2B-2F1E-4A9E-9A88-4C3B2A1E8F01}
AppName=Orien
AppVersion={#MyAppVersion}
AppPublisher=Islahul Kafa
AppPublisherURL=https://github.com/islahulkafa/orien
AppSupportURL=https://github.com/islahulkafa/orien/issues
DefaultDirName={localappdata}\Programs\Orien
DefaultGroupName=Orien
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=orien-v{#MyAppVersion}-x86_64-setup
SetupIconFile=orien.ico
UninstallDisplayIcon={app}\orien.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "fileassoc"; Description: "Associate common audio files (.flac, .mp3, .m4a, .wav, .ogg, .opus, .m3u8) with Orien"; GroupDescription: "File Associations:"

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Orien"; Filename: "{app}\orien.exe"
Name: "{autodesktop}\Orien"; Filename: "{app}\orien.exe"; Tasks: desktopicon

[Registry]
; Per-user ProgID & Application registration
Root: HKCU; Subkey: "Software\Classes\Orien.AudioFile"; ValueType: string; ValueName: ""; ValueData: "Orien Audio File"; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Orien.AudioFile"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Orien Audio File"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Orien.AudioFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\orien.exe,0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Orien.AudioFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\orien.exe"" ""%1"""; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\Applications\orien.exe"; ValueType: string; ValueName: ""; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\orien.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\orien.exe"" ""%1"""; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Orien\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Orien"; Tasks: fileassoc; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Orien\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Bit-accurate desktop music player and local library manager"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Orien"; ValueData: "Software\Orien\Capabilities"; Tasks: fileassoc; Flags: uninsdeletevalue

; Extension bindings
Root: HKCU; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.alac\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.aiff\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.aif\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.wv\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m3u\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.m3u8\OpenWithProgids"; ValueType: string; ValueName: "Orien.AudioFile"; ValueData: ""; Tasks: fileassoc; Flags: uninsdeletevalue

Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".alac"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aiff"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aif"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wv"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "Orien.AudioFile"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Orien\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "Orien.AudioFile"; Tasks: fileassoc

[Run]
Filename: "{app}\orien.exe"; Description: "{cm:LaunchProgram,Orien}"; Flags: nowait postinstall skipifsilent
