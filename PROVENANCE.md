# Provenance

This file records where the code of omnirig-rs comes from, under which terms, and what is kept out of it.

## The source

| Source | Version | Use |
|---|---|---|
| OmniRig by Alex Shovkoplyas, VE3NEA, <https://github.com/VE3NEA/OmniRig> | 1.20, commit `e2f5d9ba7f0d7a3563e49fa2f3de417bfc8c749f` (2024-11-04) | the base of the port |
| "Rig Description file structure", <https://www.dxatlas.com/OmniRig/IniStru.txt> | as published | the format of the `.ini` files |

`scripts/fetch-reference.sh` clones the repository into `reference/OmniRig` and checks out the pinned commit. Nothing of it is stored in this repository.

The core that is ported:

| File | What it does |
|---|---|
| `RigCmds.pas` | reads and validates a rig description |
| `RigObj.pas` | builds commands, encodes and decodes values, reads replies |
| `CustRig.pas` | the exchange with the radio: polling, timeouts, online state |
| `CmdQue.pas` | the command queue |
| `ByteFuns.pas`, `Lib/AlStrLst.pas` | byte and string helpers the above rely on |
| `AutoRig.pas` | the client operations: split, simplex, receive and transmit frequency |
| `RigSett.pas`, `Lib/AlComPrt.pas` | serial port settings and how replies are framed |
| `AutoApp.pas`, `AutoRig.pas`, `AutoPort.pas`, `OmniRig.ridl`, `OmniRig_TLB.pas` | the COM objects and their events |
| `Main.pas`, `Main.dfm` | the settings window, the start of the program, one copy at a time |

Not ported: the Win32 port thread, whose work the runner of the engine and the `serialport` crate do, and `Lib/ScrFctry.pas`, which makes the objects safe for scripts in web pages of Internet Explorer.

## Files taken from the source

| File | From | Why |
|---|---|---|
| `crates/omnirig-app/res/OmniRig.tlb` | `OmniRig.tlb` of the pinned commit, byte for byte, SHA-256 `9b050dd111ea9b181a99be1732cbdb1a5572c752a8edfe5a73f704bd4af7e66e` | the type library of OmniRig 1.20, built into the program: with it the COM server has the names, numbers and GUIDs of the original by construction |

The type library is the compiled `OmniRig.ridl` and comes under the same terms as the rest of the repository.

The logo in `assets/` and the icon made from it (`crates/omnirig-app/res/omnirig.ico`) belong to the owner of this repository (cyberdev.space).

## Its license

The author has stated two licenses:

- every source file of the repository (all but the generated `OmniRig_TLB.pas`) has carried a Mozilla Public License 2.0 header since the first commit, 2016-12-17;
- the repository's `LICENSE` file, added on 2024-11-04, is the MIT license.

omnirig-rs is released under the MPL 2.0. That keeps the terms of the file headers, and the MIT license permits it. Each file ported from OmniRig keeps the MPL notice and the original copyright line. The MIT notice of the original, as its terms require:

```
MIT License

Copyright (c) 2024 Alex Shovkoplyas

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Rig description files

The `.ini` files that describe each radio are not part of the OmniRig repository. They are written by the author of OmniRig and by many radio amateurs, whose names are in the files, and are given out as the "Rig INI files" pack on <https://www.dxatlas.com/OmniRig/>. No license for them has been found.

`rigs/` holds 172 descriptions and 4 text files with comments. The owner of this repository decided to store them and took them from the folder used with OmniRig: 175 files are byte for byte those of the pack (newest file dated 2026-02-25), and `FT-991A.ini` came into that folder from elsewhere. They are not changed here.

The installers and the zip files of a release carry them too, inside the program and in its `Rigs` folder. On 2026-12-04 the owner made the repository and its releases public with them, as OmniRig gives them out, before their license was settled. Whoever holds rights in a description and wants it out of here is asked to open an issue, and it will be taken out.

## Sources that are not used

- Hamlib (LGPL-2.1-or-later): its code would bind the port to its license.
- OmniRig 2.x by Stephan Andratsch, HB9RYZ: no license for its code has been established.
- Other ports and reimplementations of OmniRig, in any language: they depart from the Pascal original in places, and the port follows the original.

Their documentation may be read.

## Tools

The port is written with an AI coding assistant (Claude Code). A language model may have seen public source code during its training. The safeguard is that every routine is translated from the pinned OmniRig source and checked against it.
