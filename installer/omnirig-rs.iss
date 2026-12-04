; This Source Code Form is subject to the terms of the Mozilla Public
; License, v. 2.0. If a copy of the MPL was not distributed with this
; file, You can obtain one at http://mozilla.org/MPL/2.0/.

; The installer of omnirig-rs, for Inno Setup 7. OmniRig 1.20 comes with an
; Inno Setup installer as well, and this one does what that one does: it puts
; the 32-bit program into Program Files with the rig descriptions in Rigs next
; to it, registers the COM server for all users, and its uninstaller takes all
; of that away.
;
; CI builds it from the root of the repository, after the 32-bit program:
;
;   ISCC.exe /DVersion=<the version in Cargo.toml> installer\omnirig-rs.iss
;
; and the setup file comes out in dist\.

#ifndef Version
  #error Give the version: ISCC.exe /DVersion=<the version in Cargo.toml>
#endif

[Setup]
; how Windows knows the program; a new value would install an update beside
; the program instead of over it
AppId={{FE88C7A6-B921-400D-A4E0-61AE1BE81F13}
AppName=omnirig-rs
AppVersion={#Version}
AppPublisher=UR3PKI
AppPublisherURL=https://cyberdev.space
VersionInfoVersion={#Version}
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
OutputBaseFilename=omnirig-rs-{#Version}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; the 32-bit program, as OmniRig 1.20 is: it serves 32-bit and 64-bit clients
; alike and is registered where an installed OmniRig is
Source: "..\target\i686-pc-windows-msvc\release\omnirig.exe"; DestDir: "{app}"; Flags: ignoreversion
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
