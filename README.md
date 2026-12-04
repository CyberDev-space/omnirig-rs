# omnirig-rs

A Rust port of [OmniRig](https://www.dxatlas.com/OmniRig/) 1.20, the rig control program by Alex Shovkoplyas, VE3NEA.

OmniRig controls radio transceivers over CAT without code for each model: a rig description file (`.ini`) lists the commands to send and where the values are in the replies. Programs on Windows (loggers, digital mode programs) use it through COM, as the object `OmniRig.OmniRigX`.

omnirig-rs is the same program:

- the engine reads the same rig descriptions and is meant to put the same bytes on the wire as the original, except where the original is wrong: its bugs are fixed, not copied;
- on Windows it is the COM server `OmniRig.OmniRigX`, with the GUIDs and the type library of OmniRig 1.20, so the programs that work with OmniRig work with it unchanged;
- its settings window has the fields of the original "Omni-Rig Settings" window, in a light and a dark theme;
- closing the window keeps the program in the notification area; its menu there has "Settings..." and "Exit".

Rust programs on any platform can use the engine directly, without COM: the crate `omnirig` in `crates/omnirig`.

## Status

The engine, the COM server and the window are ported and tested against a simulated radio, the COM server between two processes under wine and on Windows. It has not been compared with OmniRig on a real radio yet.

| Part | OmniRig source | State |
|---|---|---|
| Rig description parser | `RigCmds.pas` | ported; all 172 files in `rigs/` load without a complaint |
| Value formats, commands, replies | `RigObj.pas` | ported |
| Queue, polling, timeouts | `CmdQue.pas`, `CustRig.pas` | ported |
| Split, simplex, receive and transmit frequency | `AutoRig.pas` | ported |
| Settings, rig list | `RigSett.pas`, `Main.pas` | ported |
| Serial port and reply framing | `Lib/AlComPrt.pas` | ported; the Win32 calls are replaced by the `serialport` crate |
| COM objects `OmniRigX`, `RigX`, `PortBits` and their events | `AutoApp.pas`, `AutoRig.pas`, `AutoPort.pas`, `OmniRig.ridl` | ported; the type library is that of OmniRig 1.20 |
| Settings window, one copy of the program at a time | `Main.pas`, `Main.dfm` | ported, with a new look |
| Icon in the notification area | – | new |

Where omnirig-rs knowingly differs from OmniRig: [docs/deviations.md](docs/deviations.md).

## Use on Windows

Windows 10 or newer. The releases of this repository have installers of the 32-bit and of the 64-bit program, `omnirig-rs-<version>-windows-x86-setup.exe` and `…-x64-setup.exe`, which put it into Program Files with the rig descriptions in `Rigs`, register it for all users and come with an uninstaller, and the same programs in portable zip files, to run without installing. What each one is for: [docs/release-notes.md](docs/release-notes.md).

Start `omnirig.exe`. At every start it registers itself as `OmniRig.OmniRigX`, as OmniRig does: for all users when it runs as administrator, for the current user otherwise. A program that creates the object starts it with the switch `-Embedding`, and it ends when the last such program lets go of it.

The registration points to the program that ran last. Started once, omnirig-rs takes over from an installed OmniRig, and OmniRig takes over again when it is started or installed. The two find each other at start, so only one of them runs at a time.

Windows keeps the registrations for 32-bit and for 64-bit programs apart, and a program gets the server registered for its own bitness, the other one only if there is none. omnirig-rs registers itself for its own bitness: the 32-bit program takes over from OmniRig 1.20, which is 32-bit, for all programs, the 64-bit one only for 64-bit programs. So each installer stops while OmniRig is registered for the other bitness.

```
omnirig [options]

  /regserver        write the registry entries of the COM server and end
  /unregserver      take them away and end
  --config <file>   the settings file to use
  --sim-radio       RIG 1 talks to a simulated TS-480, not to a serial port
  --picture <file>  save a picture of the settings window as PNG and end;
                    with --tab <1|2|3> and --theme <light|dark>
```

A program that runs as administrator sees only the registration for all users: run `omnirig.exe /regserver` as administrator once for it.

## Files

| What | Where |
|---|---|
| Settings | `%APPDATA%\omnirig-rs\OmniRig.ini` on Windows, `~/.config/omnirig-rs/OmniRig.ini` on Linux. If the file is not there yet, the settings of OmniRig (`%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`) are read; that file is never written. |
| Log | `[Debug] Log=1` in the settings writes the log of OmniRig next to the settings file, with its name and the extension `.log` |
| Theme | `[General] Theme=System`, `Light` or `Dark`; the button in the window goes round them |
| Rig descriptions | the 172 files of `rigs/` are built in, and the installers and the portable zip files put `rigs/` next to the program as `Rigs` as well. A file in a `Rigs` folder next to the program or next to the settings file replaces the built-in one of the same name, or adds a rig; the folder next to the settings file wins, and an update does not touch it. |

The settings file has the format of OmniRig, so the two can read each other's files.

## Linux

The same program runs on Linux with its window, without COM and without the icon: closing the window ends it. Rust programs use the crate `omnirig` directly.

## Building

```sh
cargo test
scripts/fetch-reference.sh   # the OmniRig source the port follows, into reference/
```

CI builds the Windows program, 32-bit like OmniRig 1.20 and 64-bit, and tests each with 32-bit and 64-bit clients. It makes an installer of each with Inno Setup 7 (`installer/omnirig-rs.iss`) and a portable zip file of each, installs, uses and uninstalls both installers, and keeps all of them as the artifact of the run.

Bumping `version` in `Cargo.toml` is the release. Once CI passes on `main` with a version that has no tag yet, `.github/workflows/release.yml` tags that commit `v<version>` and publishes the installers, the portable zip files and `SHA256SUMS` of that run, with [docs/release-notes.md](docs/release-notes.md) as the text of the release.

On Linux the program can be built and tested with MinGW and wine:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --target x86_64-pc-windows-gnu
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu
```

The test of the COM server between two processes writes the registry, so it runs only with `OMNIRIG_TEST_COM=1`, and also opens the window with `OMNIRIG_TEST_WINDOW=1`. Use a wine prefix of its own, or a Windows machine without OmniRig.

## License

MPL-2.0, see [LICENSE](LICENSE). Where the code comes from and why it is under this license: [PROVENANCE.md](PROVENANCE.md).

omnirig-rs is not OmniRig and is not endorsed by its author.
