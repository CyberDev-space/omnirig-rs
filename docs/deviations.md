# Deviations from OmniRig 1.20

The rule is that omnirig-rs sends the same bytes and reports the same values as OmniRig 1.20 for the same rig description and the same replies, except where OmniRig is wrong: its bugs are fixed, not copied, and where omnirig-rs can do better, it does (CLAUDE.md). This file lists where omnirig-rs differs, and why. The second part lists what OmniRig does that is kept on purpose, because the rig descriptions or the clients depend on it, so that nobody "fixes" it by accident.

## Where omnirig-rs differs

### Multiplier and offset are kept in double precision

OmniRig keeps `Mult` and `Add` of a value in `Single`. A multiplier of 0.1 is then 0.100000001490116, and 432 100 000 Hz × 0.1 becomes 43 210 000.6, which rounds to 43 210 001. A rig description that divides the frequency by ten (FT-817, FT-857, FT-897 and others) is set 10 Hz high above about 335.5 MHz.

omnirig-rs keeps both numbers in `f64`, as they are written in the file. The 70 cm frequencies come out exact. The price is at the ties: a frequency that ends in 5 Hz, sent to a rig with 10 Hz steps, falls exactly between two steps. OmniRig rounds it up, because its multiplier is a hair above 0.1; omnirig-rs rounds it to the even step. Both are 5 Hz from what was asked.

Test: `value::tests`, `the_ft_817_multiplier_does_not_lose_ten_hertz`.

### Extended precision is not emulated

Delphi for Win32 computes in the 80-bit registers of the x87. omnirig-rs computes in 64 bits. The results differ only when a reply carries more than six decimal places within a hair of half a hertz.

### A number that does not fit its field

OmniRig writes a number into a command however many bytes it needs:

- `vfText` copies all the digits, past the end of its buffer, and the command gets the first ones: 144 000 000 in eight digits goes out as `14400000`, 14.4 MHz;
- `vfTextUD` keeps the last digits, so 12345 in five bytes is `U2345`; `vfDPIcom` keeps the end of the text, so 145.5 MHz in nine bytes is `45.500000`;
- BCD keeps the first digits, and the signed BCD formats write the sign over the byte of the two highest digits; a positive number with a digit there reads back as negative;
- `vfBinL` and `vfBinB` keep the low bytes, and do not extend the sign past four bytes; `vfYaesu` sets the sign bit over the number;
- a negative number in unsigned BCD is logged and sent as zeros;
- a result beyond 32 bits, after the multiplier, wraps around.

omnirig-rs sends no such command and logs why. A field shorter than four bytes takes a signed or an unsigned binary number, and the sign of a negative one is extended to all its bytes. The same goes for the values in a reply: a result beyond 32 bits, or a `vfBinL` or `vfBinB` value of more than four bytes that does not fit in 32 bits, is logged and not taken; OmniRig takes it wrapped around, or its first four bytes.

`vfDPIcom` is written exactly. OmniRig divides in single precision, which loses a hertz now and then: 29 999 999 Hz goes out as `29.999998`.

When a value lies past the end of its command, or its format cannot be written (`vfFloat`), OmniRig means to log the problem and go on. The format string of that log line is malformed, so the handler raises an exception of its own. The effect: nothing is logged, the command is not queued, the client gets an error, and the rest of a compound method (`SetSimplexMode`, `SetSplitMode`, setting the mode of both VFOs) is skipped. omnirig-rs does not queue the command either, logs why, and goes on with the rest of a compound method. A value past the end of its command is found already when the description is loaded (below).

Tests: `value::tests`, `a_value_that_does_not_fit_the_command_is_not_sent`.

### `vfTextUD` in a reply

OmniRig has no routine to read `vfTextUD` and reads it as `vfYaesu`, which gives nonsense. omnirig-rs reads `U` or `D` and the digits. No description in `rigs/` reads one.

### Loading a description

- The value of a write command is checked as that of a status command: its place in the command and its multiplier. OmniRig checks only the values that have a parameter name, and a value of a write command has none, so a wrong one shows only when the command is to be sent, every time.
- A bad `FlagN` mask, or a `Value` of fewer than three fields, raises an exception in OmniRig that stops the loading. The rig type stays in the list, and selecting it gives "Rig is not configured", with "Operation aborted" or "List index out of bounds" in the log. omnirig-rs logs the entry and its problem, as for any other error, and leaves the description out of the list.

All the descriptions in `rigs/` load without a complaint either way: the test `every_description_loads_without_a_complaint` checks it.

### A reply that fails its validation

OmniRig takes any reply as a sign that the rig is on-line, also one that fails the `Validate` mask of its command. So a rig that answers with noise, at a wrong baud rate for one, is reported on-line. In omnirig-rs only a reply that passes the validation brings the rig on-line. A reply to a custom command has no validation and always does.

### `ClearRit` on a rig that is not enabled

OmniRig queues the command, where it waits for nothing until the queue is cleared at the next start. omnirig-rs does not queue it, as for the other commands.

### Setting the mode of both VFOs

For a value that is not a mode, or a mode that the rig cannot set, OmniRig switches the VFOs back and forth and sets nothing. omnirig-rs sends nothing.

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

Lines end with a line feed, not CR LF. The lines about the problems that omnirig-rs handles otherwise (above) are its own, and "data sent" is written once per command, when the port reports that the command has left, and not for every transmit event of the driver. "Unable to open port" names the reason, as the window does.

### The COM server

- **Threads.** OmniRig serves its objects and fires their events on its main thread, between the messages of its window. omnirig-rs serves the calls in the multithreaded apartment and fires the events from a thread of its own, so a client that does not return from an event cannot stop the rigs or the other clients. The events and their order are those of OmniRig; `VisibleChange` and `RigTypeChange` come a moment after the change, where OmniRig fires them within it.
- **The reply to a custom command.** OmniRig keeps one command and one reply per client and fires `CustomReply` with what is there when it gets to the event, so of two replies in quick succession a client may get the second one twice. omnirig-rs fires each reply with its own command.
- **A command given as a string.** As OmniRig, omnirig-rs converts it with the ANSI code page of Windows, so that a script that makes an Icom command with `Chr(254)` sends the byte 254 also on Ukrainian or Russian Windows, where that character is `ю`. A character that the code page does not have becomes `?` or a similar letter in OmniRig; omnirig-rs sends its code if that is below 256, the byte that a program means with `ChrW(254)` or `"\u00FE"`, and `?` otherwise. Where Windows uses UTF-8 as its ANSI code page, each character below 256 is its byte.
- **A command given as an array of numbers.** OmniRig takes an array of bytes or a string and passes over anything else without a word, so `Array(&HFE, &HFE, &H94, &HE0, &H03, &HFD)` from VBScript or a list from Python does nothing. omnirig-rs takes an array of integers or of variants, each from 0 to 255, also with a first index other than 0. Anything else is passed over with a line in the log.
- **Locking the port lines.** `PortBits.Lock` and `Unlock` have empty bodies in OmniRig: a client gets False and nothing is locked. In omnirig-rs `Lock` locks the RTS and DTR lines of the rig for the client and gives True, unless another client has locked them; until the client calls `Unlock` or lets go of the object, the lines do not change for the other clients, and their attempts are logged.
- **The end of the program.** A program that a client started (`-Embedding`) ends with its last client, as in OmniRig. A program that was started by hand stays, also when its window is closed: it waits in the notification area. OmniRig ends when the last client leaves while its window is hidden.
- **Registration.** As OmniRig, the program registers itself at every start and has `/regserver` and `/unregserver`. It writes for all users when it may, as OmniRig does, and for the current user when it may not; OmniRig then stays unregistered. Not written: the keys of the component categories that `Lib/ScrFctry.pas` means to write (`Implemented  Categories`, with two spaces, so they have no effect) and the `IObjectSafety` interface, which only scripts in web pages of Internet Explorer ask for.
- **Windows 10 or newer.** OmniRig runs on older Windows too.

### The window

- **Closing it.** In OmniRig closing the window, by its close button, OK or Cancel, ends the program when no client holds an object, and hides the window otherwise. In omnirig-rs the close button, OK and Cancel hide the window to the notification area, where "Settings..." brings it back and "Exit" ends the program. While clients hold objects "Exit" asks first; if the user goes on, the calls of the clients fail, as when OmniRig is ended from the Task Manager.
- **The ports.** The list of OmniRig is fixed, `COM 1` to `COM 20`. omnirig-rs lists the ports that the system has, with names, so `COM21` and above and the devices of Linux can be chosen. A chosen port that is not there stays in the list.
- **Look.** The fields, their lists and limits are those of OmniRig. New are the logo and the callsign of the author of the port, the light and dark theme (`[General] Theme`), and a line under the fields with the status and the frequency of the rig. When the port is not available, a line under it says why: the other rig or another program has the port, there is no such port, or what the system answered. To a client the status stays "Port is not available", as in OmniRig.
- **Graphics.** OmniRig draws with GDI. omnirig-rs draws with Direct3D 12, which Windows renders in software where there is no graphics card, or with Vulkan or OpenGL where Direct3D 12 does not work, as under wine.

### The settings file

omnirig-rs keeps its settings in a folder of its own (README.md, "Files"), in the format of OmniRig. If it has none yet, it reads those of OmniRig and never writes them, so the two programs do not change each other's settings.

## What is kept on purpose

| What OmniRig does | Why it is kept | Where |
|---|---|---|
| A line without `=` in a description is not an entry; a `;` starts a comment only at the start of a line; of two sections or keys with the same name the first one counts | The descriptions are written for `GetPrivateProfileString`: `;` is a part of many commands | `profile.rs` |
| A description with an error is left out of the list | A description with a mistake cannot be trusted with the rig; the log says what is wrong | `rig_types.rs` |
| In a text mask `.` is any byte; in a hex mask a zero byte is any byte | The file format, `IniStru.txt` | `commands.rs`, `flags_from_mask` |
| `vfFloat` cannot be written, only read | OmniRig never could, so no description writes one, and what it was meant to write is not clear | `value.rs`, `to_float` |
| The reply to a write command is validated and then ignored | It holds nothing to read; one that fails is logged | `rig.rs` |
| A reply that arrives while the command is still being sent is accepted | Some serial drivers never report that the command has left | `rig.rs`, `recv_event` |
| After a send timeout the same command is sent again, without limit | A command cannot be sent when the port cannot send at all, through its handshake lines for one; the rig is reported as not responding, and the queue goes on when the port can send again | `rig.rs`, `timer_tick` |
| What a stopped rig knew (frequency, mode) stays readable | A client that reads a value without the status gets the last one known, as from OmniRig; the rig has new values after its first replies | `rig.rs`, `stop` |
| The mode of both VFOs is set only when it differs from the mode set last, or the rig has reported another mode since | It switches the VFOs; a client that sets the same mode again and again would switch them each time | `client.rs`, `set_both_modes` |
| An object takes one events sink: a second `Advise` fails with `CONNECT_E_ADVISELIMIT` | The connection point of OmniRig is made for one sink, and the clients take an object for each | `com/mod.rs`, `ConnectionPoint` |
| `RigTypeChange` is followed by `StatusChange` | The clients read the status anew on it | `com/mod.rs`, `Hub::rig_event` |
| A second copy of the program brings the window of the first to the front and ends. It looks for the window that Delphi makes for a program named Omni-Rig | So OmniRig and omnirig-rs keep each other out too | `shell.rs` |
