# omnirig-rs

Rust port of the core of OmniRig 1.20 (see README.md). The license is MPL-2.0; where the code may come from is in PROVENANCE.md.

## Source rules

- Port only from `reference/OmniRig` at the commit pinned in `scripts/fetch-reference.sh`, and from `IniStru.txt` for the file format. Run the script first.
- Never read or port the code of Hamlib, of OmniRig 2.x or of any other port of OmniRig (PROVENANCE.md, "Sources that are not used").
- The rig description files in `rigs/` are stored at the owner's decision; their license is unknown (PROVENANCE.md, "Rig description files"). Keep them byte for byte: they are the data the port has to agree with OmniRig on. Settle their license before the repository or a crate with them is made public.

## Compatibility rule

For the same `.ini` file and the same replies from the radio, omnirig-rs sends the same bytes and reports the same values as OmniRig 1.20 on Windows.

- Where OmniRig relies on Delphi or Win32 behaviour (`TIniFile` over `GetPrivateProfileString`, `StrToInt`, `Format`, `Round`), reproduce that behaviour and pin it with a test.
- Where OmniRig has a bug, decide case by case and record the decision in `docs/deviations.md`. Read that file first: it also lists the oddities that are kept on purpose.

## Working rules

- `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` must be clean before a change is done.
- A file ported from OmniRig starts with the MPL-2.0 notice and the original copyright line.
- Name the Pascal routine each function comes from in its doc comment (`RigCmds.pas, TRigCommands.LoadValue`), so it can be checked against the original.
