; The installer, for one person and without an administrator. tools/package-windows gives it the names in capitals, and
; Source (the folder with the app), Kind (x64 or arm64) and Endings (of the files it opens, each with ";" behind).

[Setup]
; Known by this for ever: the next version finds the one that is installed by it
AppId={#APP_ID}
AppName={#APP_NAME}
AppVersion={#APP_VERSION}
AppPublisher=Avi Labs
AppPublisherURL=https://{#APP_SITE}
AppSupportURL=https://{#APP_SITE}
VersionInfoVersion={#APP_VERSION}.{#APP_BUILD}
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#APP_NAME}
; Nothing to decide: it opens, says what it installs, and does it
DisableDirPage=yes
DisableProgramGroupPage=yes
; What WinUI 3 runs on, as in App.csproj
MinVersion=10.0.17763
#if Kind == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern dynamic
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#APP_NAME}.exe
UninstallDisplayName={#APP_NAME}
; Tells Explorer about "Open with" at once
ChangesAssociations=yes
; Program.cs holds this while the app runs, so that nothing of it is left behind
AppMutex={#APP_ID}

[Languages]
Name: en; MessagesFile: compiler:Default.isl

[Files]
Source: {#Source}\*; DestDir: {app}; Flags: recursesubdirs ignoreversion

[Icons]
Name: {autoprograms}\{#APP_NAME}; Filename: {app}\{#APP_NAME}.exe

[Registry]
; In "Open with", but for nobody the program that opens their pictures without being asked
#define Picture APP_ID + ".picture"
Root: HKA; Subkey: Software\Classes\{#Picture}; ValueType: string; ValueName: FriendlyTypeName; ValueData: {#APP_NAME}; Flags: uninsdeletekey
Root: HKA; Subkey: Software\Classes\{#Picture}\Application; ValueType: string; ValueName: ApplicationName; ValueData: {#APP_NAME}
Root: HKA; Subkey: Software\Classes\{#Picture}\DefaultIcon; ValueType: string; ValueData: "{app}\{#APP_NAME}.exe,0"
Root: HKA; Subkey: Software\Classes\{#Picture}\shell\open\command; ValueType: string; ValueData: """{app}\{#APP_NAME}.exe"" ""%1"""
#sub AddEnding
  #define Ending Copy(Left, 1, Pos(";", Left) - 1)
  #expr Left = Copy(Left, Pos(";", Left) + 1)
Root: HKA; Subkey: Software\Classes\{#Ending}\OpenWithProgids; ValueType: string; ValueName: {#Picture}; ValueData: ""; Flags: uninsdeletevalue
#endsub
#define Left Endings
#for {0; Pos(";", Left) > 0; 0} AddEnding

[Run]
Filename: {app}\{#APP_NAME}.exe; Description: {cm:LaunchProgram,{#APP_NAME}}; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; The answers about crash reports, and results that weren't saved
Type: filesandordirs; Name: {localappdata}\{#APP_ID}
Type: filesandordirs; Name: {%TEMP}\{#APP_ID}
