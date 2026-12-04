# omnirig-rs

A Rust port of [OmniRig](https://www.dxatlas.com/OmniRig/) 1.20, the rig control program by Alex Shovkoplyas, VE3NEA.

OmniRig controls radio transceivers over CAT without code for each model: a rig description file (`.ini`) lists the commands to send and where the values are in the replies. Programs on Windows (loggers, digital mode programs) use it through COM, as the object `OmniRig.OmniRigX`.

omnirig-rs is the same program:

- the engine reads the same rig descriptions and is meant to put the same bytes on the wire as the original, except where the original is wrong: its bugs are fixed, not copied;
- on Windows it is the COM server `OmniRig.OmniRigX`, with the GUIDs and the type library of OmniRig 1.20, so the programs that work with OmniRig work with it unchanged;
- its settings window has the fields of the original "Omni-Rig Settings" window, in a light and a dark theme;
- closing the window keeps the program in the notification area; its menu there has "Settings..." and "Exit".

<p align="center">
  <img src="docs/images/rig1-light.png" width="340" alt="The settings window of omnirig-rs, RIG 1, light theme: a TS-480 on COM5, on-line at 14 074 000 Hz">
  <img src="docs/images/rig1-dark.png" width="340" alt="The same window in the dark theme">
</p>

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

## Setting up a rig

1. Install omnirig-rs and start it from the Start menu. If OmniRig is installed, its settings are taken over the first time.
2. On the tab **RIG 1** choose the **Rig type** and the **Port**, set the line as the CAT menu of the rig has it, and press **OK**.
3. The line under the fields says **On-line** and shows the frequency of the rig. If it does not, it says what is wrong: see [The status line](#the-status-line).
4. In the program that should control the rig choose OmniRig and the rig: in WSJT-X, for example, *Settings → Radio → Rig: OmniRig Rig 1*.

omnirig-rs controls two rigs at once, **RIG 1** and **RIG 2**, each with a tab of its own, and every program picks one of them. A rig that is not used has the rig type `NONE`. A port is opened by one rig only, so two rigs cannot share one.

### The fields

| Field | What it is | What to set |
|---|---|---|
| **Rig type** | The rig description: the `.ini` file of that name, which says which commands to send and where the values are in the replies. `NONE` leaves the rig unused. | Your model. If it is not in the list, the description of a related model of the same maker may work, or put a description of your own into a `Rigs` folder (see [Files](#files)). |
| **Port** | The serial port of the CAT cable or of the USB of the rig. The list has the ports that the system has now; a chosen port that is not there stays chosen. | On Windows the `COM` port that Device Manager shows for the rig under *Ports (COM & LPT)*. It appears only while the rig or its interface is on and plugged in. |
| **Baud rate** | The speed of the line in bits per second, from 110 to 256000. | The CAT speed set in the menu of the rig. With any other speed the rig does not answer. |
| **Data bits** | 5, 6, 7 or 8 bits in a character. | What the manual of the rig names, nearly always 8. |
| **Parity** | None, Odd, Even, Mark or Space: a bit for checking each character. As in OmniRig, the parity of what arrives is not checked. | Nearly always None. |
| **Stop bits** | 1, 1.5 or 2 bits after each character. | What the manual names: usually 1, 2 for some older rigs (Yaesu FT-817, for example). |
| **RTS** | The RTS line of the port. *Low* and *High* hold it so all the time; a program can switch it through OmniRig. *Handshake* makes it hardware flow control with CTS: a command goes out only while the rig raises CTS. | *High*, unless the interface needs otherwise. Some interfaces take their power from RTS and DTR; others key the transmitter or send CW with them: if the rig goes to transmit as soon as the port opens, set that line to *Low*. *Handshake* only if the manual of the rig asks for RTS/CTS flow control. |
| **DTR** | The DTR line of the port: *Low* or *High*, held so, and a program can switch it. | *High*, with the same care as RTS. |
| **Poll int., ms** | How often the rig is asked for its state: the frequencies, the mode, split, RIT, XIT, transmit. Every this many milliseconds the status commands of the description are queued again. 100 to 2000; new rigs start at 500. | Lower makes the programs follow the knob of the rig sooner, and keeps the line busier. |
| **Timeout, ms** | How long one command may take: to leave the port, and then for its reply to come. A command that has not left in time is sent again; a reply that has not come in time is given up, the next command goes, and the rig shows *Rig is not responding* until it answers again. 100 to 4000; new rigs start at 4000. | Longer than the rig needs to answer the longest command at its baud rate. If a rig that works shows *Rig is not responding* now and then, raise it. |

**OK** stops both rigs, gives them the settings, starts them again and saves the settings (see [Files](#files)); **Cancel** forgets the changes. Both, and the close button, hide the window: the icon in the notification area brings it back with *Settings...* and ends the program with *Exit*, which asks first while programs use it. The button at the top right switches the theme between that of the system, light and dark. **About** names OmniRig, its author and this port.

### The status line

The line under the fields shows the rig of the tab with the settings it has now, that is after **OK**.

| Status | What it means |
|---|---|
| 🟢 **On-line** | The rig answers; its frequency is on the right. |
| 🟡 **Rig is not responding** | The port is open, but the rig does not answer: the rig type, the baud rate or another line setting is not the one of the rig, CAT is off in its menu, or the rig is off. |
| 🔴 **Port is not available** | The port does not open. The line under it says why. |
| ⚪ **Rig is not configured** | The rig type is `NONE`. |

Why a port does not open:

- `COM5 is used by RIG 1`: both rigs are set to one port. Give the other rig its own port, or the rig type `NONE`.
- `COM5 is used by another program`: another program has the port open, such as a logger or a digital mode program that talks to the rig itself, or a second copy of WSJT-X with Hamlib. Close it, or let it use the rig through OmniRig.
- `There is no COM5 on this computer`: the rig or its interface is off or unplugged, or Windows gave it another number: see Device Manager.
- anything else: the words of the system, such as a driver that refuses the line settings.

Programs get only *Port is not available*, as from OmniRig. omnirig-rs tries to open the port again every 100 ms, so the rig comes back by itself once the port is free.

<p align="center">
  <img src="docs/images/rig2-port-in-use.png" width="340" alt="RIG 2 with Port is not available, and under it: COM5 is used by RIG 1">
  <img src="docs/images/about-dark.png" width="340" alt="The About tab, dark theme">
</p>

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
