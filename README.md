# omnirig-rs

A Rust port of the core of [OmniRig](https://www.dxatlas.com/OmniRig/) 1.20, the rig control engine by Alex Shovkoplyas, VE3NEA.

OmniRig controls radio transceivers over CAT without code for each model: a rig description file (`.ini`) lists the commands to send and where the values are in the replies. omnirig-rs reads the same files and is meant to put the same bytes on the wire as the original, on any platform and without COM.

## Status

The engine is ported and tested against a simulated radio. It has not been compared with OmniRig on a real radio yet.

| Part | OmniRig source | State |
|---|---|---|
| Rig description parser | `RigCmds.pas` | ported; all 172 files in `rigs/` load without a complaint |
| Value formats, commands, replies | `RigObj.pas` | ported |
| Queue, polling, timeouts | `CmdQue.pas`, `CustRig.pas` | ported |
| Split, simplex, receive and transmit frequency | `AutoRig.pas` | ported |
| Settings, rig list | `RigSett.pas`, `Main.pas` | ported |
| Serial port and reply framing | `Lib/AlComPrt.pas` | ported; the Win32 calls are replaced by the `serialport` crate |

Where omnirig-rs knowingly differs from OmniRig: [docs/deviations.md](docs/deviations.md).

## Building

```sh
cargo test
scripts/fetch-reference.sh   # the OmniRig source the port follows, into reference/
```

## License

MPL-2.0, see [LICENSE](LICENSE). Where the code comes from and why it is under this license: [PROVENANCE.md](PROVENANCE.md).

omnirig-rs is not OmniRig and is not endorsed by its author.
