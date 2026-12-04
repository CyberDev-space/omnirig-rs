# Deviations from OmniRig 1.20

The rule is that omnirig-rs sends the same bytes and reports the same values as OmniRig 1.20 for the same rig description and the same replies. This file lists where it does not, and why. The second part lists oddities of OmniRig that are kept, so that nobody "fixes" them by accident.

## Where omnirig-rs differs

### Multiplier and offset are kept in double precision

OmniRig keeps `Mult` and `Add` of a value in `Single`. A multiplier of 0.1 is then 0.100000001490116, and 432 100 000 Hz × 0.1 becomes 43 210 000.6, which rounds to 43 210 001. A rig description that divides the frequency by ten (FT-817, FT-857, FT-897 and others) is set 10 Hz high above about 335.5 MHz.

omnirig-rs keeps both numbers in `f64`, as they are written in the file. The 70 cm frequencies come out exact. The price is at the ties: a frequency that ends in 5 Hz, sent to a rig with 10 Hz steps, falls exactly between two steps. OmniRig rounds it up, because its multiplier is a hair above 0.1; omnirig-rs rounds it to the even step. Both are 5 Hz from what was asked.

Test: `value::tests`, `the_ft_817_multiplier_does_not_lose_ten_hertz`.

### Extended precision is not emulated

Delphi for Win32 computes in the 80-bit registers of the x87. omnirig-rs computes in 64 bits. The results differ only when a reply carries more than six decimal places within a hair of half a hertz.

### A value that cannot be put in a command

When the value does not fit its place in the command, or its format cannot be written (`vfFloat`), OmniRig means to log the problem and go on. The format string of that log line is malformed, so the handler raises an exception of its own. The effect: nothing is logged, the command is not queued, the client gets an error, and the rest of a compound method (`SetSimplexMode`, `SetSplitMode`, setting the mode of both VFOs) is skipped.

omnirig-rs does not queue the command either. It logs the line that OmniRig meant to log, and it goes on with the rest of a compound method.

None of the descriptions in `rigs/` can get there: the test `every_value_of_a_write_command_fits_the_command` checks it.

### Times come from a clock that does not jump

OmniRig compares wall-clock times, so a change of the system clock can time a command out. omnirig-rs takes the time from whoever runs the rig (`Rig::poll`, `Rig::timer_tick`), and the runner uses a monotonic clock.

### The first command leaves a few milliseconds later

`TCustomRig.Start` sends the first command at once. In omnirig-rs it goes out with the next `Rig::poll`, at most 5 ms later with the runner. Likewise, commands without a reply follow each other one poll apart.

### Port names

A port is a name (`COM3`, `/dev/ttyUSB0`), not a COM port number. In the settings file `Port` is still a number when the name is `COM<n>`, so OmniRig and omnirig-rs can read each other's files.

### Settings out of range

A position outside its list (`BaudRate=99`) makes OmniRig fail with a list index error. omnirig-rs takes the default instead.

### A serial device that went away

OmniRig never closes a port after an error, so when an unplugged USB adapter is back the rig stays "not responding" until the settings are applied again. omnirig-rs closes the port on an I/O error, reports "Port is not available" and tries to open it every 100 ms, as OmniRig does for a port that was busy at the start.

### Serial line details outside Windows

- One and a half stop bits do not exist in POSIX; two are used.
- Mark and Space parity work on Linux only. Elsewhere the port does not open with them.
- Linux raises DTR and RTS when a port is opened. With "Low" they are lowered right after, so the lines pulse once at each opening.

### The debug log

Lines end with a line feed, not CR LF. Two lines differ: the one about a value that cannot be put in a command (above), and "data sent", which is written once per command, when the port reports that the command has left, and not for every transmit event of the driver.

### The COM server

- **Threads.** OmniRig serves its objects and fires their events on its main thread, between the messages of its window. omnirig-rs serves the calls in the multithreaded apartment and fires the events from a thread of its own, so a client that does not return from an event cannot stop the rigs or the other clients. The events and their order are those of OmniRig; `VisibleChange` and `RigTypeChange` come a moment after the change, where OmniRig fires them within it.
- **The reply to a custom command.** OmniRig keeps one command and one reply per client and fires `CustomReply` with what is there when it gets to the event, so of two replies in quick succession a client may get the second one twice. omnirig-rs fires each reply with its own command.
- **A command given as a string.** OmniRig converts it with the ANSI code page of Windows. omnirig-rs takes each character below 256 as one byte and sends `?` for the others. CAT commands are ASCII, where the two agree.
- **The end of the program.** A program that a client started (`-Embedding`) ends with its last client, as in OmniRig. A program that was started by hand stays, also when its window is closed: it waits in the notification area. OmniRig ends when the last client leaves while its window is hidden.
- **Registration.** As OmniRig, the program registers itself at every start and has `/regserver` and `/unregserver`. It writes for all users when it may, as OmniRig does, and for the current user when it may not; OmniRig then stays unregistered. Not written: the keys of the component categories that `Lib/ScrFctry.pas` means to write (`Implemented  Categories`, with two spaces, so they have no effect) and the `IObjectSafety` interface, which only scripts in web pages of Internet Explorer ask for.
- **Windows 10 or newer.** OmniRig runs on older Windows too.

### The window

- **Closing it.** In OmniRig closing the window, by its close button, OK or Cancel, ends the program when no client holds an object, and hides the window otherwise. In omnirig-rs the close button, OK and Cancel hide the window to the notification area, where "Settings..." brings it back and "Exit" ends the program. "Exit" ends it also while clients hold objects: their calls fail then, as when OmniRig is ended from the Task Manager.
- **The ports.** The list of OmniRig is fixed, `COM 1` to `COM 20`. omnirig-rs lists the ports that the system has, with names, so `COM21` and above and the devices of Linux can be chosen. A chosen port that is not there stays in the list.
- **Look.** The fields, their lists and limits are those of OmniRig. New are the logo and the callsign of the author of the port, the light and dark theme (`[General] Theme`), and a line under the fields with the status and the frequency of the rig.
- **Graphics.** OmniRig draws with GDI. omnirig-rs draws with Direct3D 12, which Windows renders in software where there is no graphics card, or with Vulkan or OpenGL where Direct3D 12 does not work, as under wine.

### The settings file

omnirig-rs keeps its settings in a folder of its own (README.md, "Files"), in the format of OmniRig. If it has none yet, it reads those of OmniRig and never writes them, so the two programs do not change each other's settings.

## Oddities that are kept

| What OmniRig does | Where |
|---|---|
| A line without `=` in a description is not an entry; a `;` starts a comment only at the start of a line; of two sections or keys with the same name the first one counts | `profile.rs` |
| The `Value` of a write command is not checked when the file is loaded | `commands.rs`, `load_write_cmd` |
| A bad `FlagN` mask in a status command aborts the loading; the rig type stays in the list and selecting it gives "Rig is not configured" | `rig_types.rs` |
| A description with any other error is left out of the list | `rig_types.rs` |
| In a text mask `.` is any byte; in a hex mask a zero byte is any byte | `commands.rs`, `flags_from_mask` |
| A number that is too long for its text field loses its last digits | `value.rs`, `to_text` |
| A negative number in unsigned BCD is sent as zeros | `value.rs` |
| `vfFloat` cannot be written, only read | `value.rs`, `to_float` |
| Results wrap to 32 bits | `value.rs` |
| `vfDPIcom` divides in single precision | `value.rs`, `to_dp_icom` |
| A reply that fails validation still brings the rig on-line | `rig.rs`, `recv_event` |
| The reply to a write command is validated and then ignored | `rig.rs` |
| A reply that arrives while the command is still being sent is accepted | `rig.rs`, `recv_event` |
| After a send timeout the same command is sent again, without limit | `rig.rs`, `timer_tick` |
| What a stopped rig knew (frequency, mode) stays readable | `rig.rs`, `stop` |
| `ClearRit` does not check that the rig is enabled | `client.rs` |
| The mode of both VFOs is set only when it differs from the mode set last | `client.rs`, `set_both_modes` |
| `PortBits.Lock` does nothing and returns False, which is what a client gets from its empty body in OmniRig; `Unlock` does nothing | `com/mod.rs` |
| An object takes one events sink: a second `Advise` fails with `CONNECT_E_ADVISELIMIT` | `com/mod.rs`, `ConnectionPoint` |
| `RigTypeChange` is followed by `StatusChange` | `com/mod.rs`, `Hub::rig_event` |
| A custom command that is neither an array of bytes nor a string is passed over without an error | `com/mod.rs`, `SendCustomCommand` |
| A second copy of the program brings the window of the first to the front and ends. It looks for the window that Delphi makes for a program named Omni-Rig, so OmniRig and omnirig-rs keep each other out too | `shell.rs` |
