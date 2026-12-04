; This Source Code Form is subject to the terms of the Mozilla Public
; License, v. 2.0. If a copy of the MPL was not distributed with this
; file, You can obtain one at http://mozilla.org/MPL/2.0/.

; The installers of omnirig-rs, for Inno Setup 7. OmniRig 1.20 comes with an
; Inno Setup installer as well, and these do what that one does: they put the
; program into Program Files with the rig descriptions in Rigs next to it,
; register the COM server for all users, and their uninstaller takes all of
; that away.
;
; There are two, for the 32-bit program, as OmniRig 1.20 is, and for the
; 64-bit one. CI builds them from the root of the repository, after the
; programs:
;
;   ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=x86 installer\omnirig-rs.iss
;   ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=x64 installer\omnirig-rs.iss
;
; and the setup files come out in dist\.

#ifndef Version
  #error Give the version: ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=<x86 or x64>
#endif
#ifndef Arch
  #error Give the architecture: ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=<x86 or x64>
#endif
; Windows keeps the COM servers for 32-bit and for 64-bit programs apart, in
; two views of the registry, and the program registers itself in the view of
; its own bitness
#if Arch == "x86"
  #define Target "i686-pc-windows-msvc"
  #define OtherView "HKLM64"
#elif Arch == "x64"
  #define Target "x86_64-pc-windows-msvc"
  #define OtherView "HKLM32"
#else
  #error Arch is x86 or x64
#endif

[Setup]
; how Windows knows the program; a new value would install an update beside
; the program instead of over it. Both installers have it: Inno Setup keeps
; a 32-bit and a 64-bit installation apart by their bitness.
AppId={{FE88C7A6-B921-400D-A4E0-61AE1BE81F13}
AppName=omnirig-rs
AppVersion={#Version}
AppPublisher=UR3PKI
AppPublisherURL=https://cyberdev.space
VersionInfoVersion={#Version}
#if Arch == "x64"
; a 64-bit setup, which installs into Program Files, not Program Files (x86)
SetupArchitecture=x64
#endif
DefaultDirName={autopf}\omnirig-rs
DisableProgramGroupPage=yes
; Program Files, and the registration for all users
PrivilegesRequired=admin
; the oldest Windows that Rust programs run on
MinVersion=10.0
; OmniRig and omnirig-rs hold this mutex while they run (Main.pas)
AppMutex=OMNIRIG
SetupIconFile=..\crates\omnirig-app\res\omnirig.ico
UninstallDisplayIcon={app}\omnirig.exe
WizardStyle=modern
ShowLanguageDialog=auto
OutputDir=..\dist
OutputBaseFilename=omnirig-rs-{#Version}-windows-{#Arch}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[CustomMessages]
#if Arch == "x86"
en.OtherServer=The COM server of OmniRig is already registered for 64-bit programs:%n%n%1%n%nThey would go on starting it while 32-bit programs start omnirig-rs, and only one of the two can run at a time. Remove that program first: uninstall it or, if it has no installer, run it with the switch /unregserver.
uk.OtherServer=COM-сервер OmniRig уже зареєстрований для 64-бітних програм:%n%n%1%n%nВони й далі запускали б його, а 32-бітні програми — omnirig-rs, тоді як працювати може лише одна з цих двох програм. Спершу приберіть ту програму: видаліть її, а якщо вона без інсталятора, запустіть її з ключем /unregserver.
#else
en.OtherServer=The COM server of OmniRig is already registered for 32-bit programs:%n%n%1%n%nThey would go on starting it while 64-bit programs start omnirig-rs, and only one of the two can run at a time. Install the 32-bit omnirig-rs instead: it takes the place of OmniRig for all programs. Or remove that program first: uninstall it or, if it has no installer, run it with the switch /unregserver.
uk.OtherServer=COM-сервер OmniRig уже зареєстрований для 32-бітних програм:%n%n%1%n%nВони й далі запускали б його, а 64-бітні програми — omnirig-rs, тоді як працювати може лише одна з цих двох програм. Встановіть натомість 32-бітну omnirig-rs: вона заступає OmniRig для всіх програм. Або спершу приберіть ту програму: видаліть її, а якщо вона без інсталятора, запустіть її з ключем /unregserver.
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; the 32-bit or the 64-bit program: either one serves 32-bit and 64-bit
; clients alike, from a process of its own
Source: "..\target\{#Target}\release\omnirig.exe"; DestDir: "{app}"; Flags: ignoreversion
; the rig descriptions are built into the program too; a file in Rigs takes
; the place of the built-in one of the same name
Source: "..\rigs\*"; DestDir: "{app}\Rigs"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\omnirig-rs"; Filename: "{app}\omnirig.exe"
Name: "{autodesktop}\omnirig-rs"; Filename: "{app}\omnirig.exe"; Tasks: desktopicon

[Run]
; run as administrator, the program registers itself for all users
Filename: "{app}\omnirig.exe"; Parameters: "/regserver"; Flags: runhidden
Filename: "{app}\omnirig.exe"; Description: "{cm:LaunchProgram,omnirig-rs}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\omnirig.exe"; Parameters: "/unregserver"; Flags: runhidden; RunOnceId: "UnregServer"

[Code]
// A client gets the COM server registered for its own bitness, and the
// other one only if there is none. With OmniRig registered for the other
// bitness, programs of that bitness would go on starting it, so Setup stops
// and names it. Ending with this message, Setup returns the exit code 7.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Server: String;
begin
  Result := '';
  if IsWin64 then
    if RegQueryStringValue({#OtherView}, 'Software\Classes\CLSID\{0839E8C6-ED30-4950-8087-966F970F0CAE}\LocalServer32', '', Server) then
      Result := FmtMessage(CustomMessage('OtherServer'), [Server]);
end;
