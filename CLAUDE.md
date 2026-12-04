# omnirig-rs

Rust port of OmniRig 1.20 (see README.md): the engine in `crates/omnirig`, the program with its settings window and, on Windows, its COM server and tray icon in `crates/omnirig-app`. The license is MPL-2.0; where the code may come from is in PROVENANCE.md.

## Source rules

- Port only from `reference/OmniRig` at the commit pinned in `scripts/fetch-reference.sh`, and from `IniStru.txt` for the file format. Run the script first.
- Never read or port the code of Hamlib, of OmniRig 2.x or of any other port of OmniRig (PROVENANCE.md, "Sources that are not used").
- The rig description files in `rigs/` are stored at the owner's decision; their license is unknown (PROVENANCE.md, "Rig description files"). Keep them byte for byte: they are the data the port has to agree with OmniRig on. The owner made the repository and its releases public with them on 2026-12-04, before their license was settled; a description whose author asks for it to be taken out is taken out. Publishing a crate with them is still to be decided.

## Compatibility rule

omnirig-rs is as close a copy of OmniRig 1.20 as it can be, but the bugs of OmniRig are fixed, never copied, and where omnirig-rs can do better than OmniRig, it does better. That is the owner's rule.

- For the same `.ini` file and the same replies from the radio, omnirig-rs sends the same bytes and reports the same values as OmniRig 1.20 on Windows, except where OmniRig is wrong.
- Where OmniRig relies on Delphi or Win32 behaviour (`TIniFile` over `GetPrivateProfileString`, `StrToInt`, `Format`, `Round`), reproduce that behaviour and pin it with a test: the rig descriptions are written for it.
- A bug of OmniRig is fixed, and the difference is recorded in `docs/deviations.md`. Read that file first. What it keeps on purpose is what the rig descriptions or the clients depend on, with the reason; none of it is a bug.

## Working rules

- `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` must be clean before a change is done.
- Code for Windows (`com/`, `shell.rs`) is checked with `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings` and tested under wine, with a prefix of its own: `WINEPREFIX=<a folder of its own> CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu` (without `WINEPREFIX`, `wine` and `winepath` make `~/.wine`), and `OMNIRIG_TEST_COM=1` for the test between two processes, which writes the registry. CI runs the same tests on Windows.
- The COM interfaces follow `crates/omnirig-app/res/OmniRig.tlb`, the type library of OmniRig 1.20, byte for byte; the test `the_interfaces_follow_the_type_library` keeps `com/interfaces.rs` in its order. Never change the type library.
- A file ported from OmniRig starts with the MPL-2.0 notice and the original copyright line.
- Name the Pascal routine each function comes from in its doc comment (`RigCmds.pas, TRigCommands.LoadValue`), so it can be checked against the original.

## Releasing

- Bumping `version` in `Cargo.toml` is the release. When CI passes on `main` with a version that has no tag yet, `.github/workflows/release.yml` tags that commit `v<version>` and publishes what CI built and tested from it: `omnirig-rs-<version>-windows-<x86|x64>-setup.exe`, `omnirig-rs-<version>-windows-<x86|x64>-portable.zip` and `SHA256SUMS`. A push without a bump releases nothing. Do not tag by hand: a tag that exists means the version is released.
- The commit that bumps the version also bumps it in `crates/omnirig-app/res/omnirig.rc` (a test checks) and rewrites `docs/release-notes.md` for it: Ukrainian first, then `# English` with the same sections in full. The release refuses notes that have no `# English` or do not name the version. The page is made from the file in the released commit: to correct a published one, run `gh release edit v<version> --notes-file docs/release-notes.md` and commit the file as well.
- The installers come from `installer/omnirig-rs.iss` (Inno Setup 7), with `/DArch=x86` or `/DArch=x64`. The program registers itself for clients of its own bitness, so the 32-bit one takes over from OmniRig 1.20 for all clients and the 64-bit one only for 64-bit clients: each installer stops in `PrepareToInstall` (exit code 7) while OmniRig is registered for the other bitness. CI downloads Inno Setup with a pinned SHA-256: to move to a newer version, take its hash from the asset digest of its GitHub release and from its `.issig` file on jrsoftware.org, and use it only if the two agree.
