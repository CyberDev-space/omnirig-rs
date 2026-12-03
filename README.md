# omnirig-rs

A Rust port of the core of [OmniRig](https://www.dxatlas.com/OmniRig/) 1.20, the rig control engine by Alex Shovkoplyas, VE3NEA.

OmniRig controls radio transceivers over CAT without code for each model: a rig description file (`.ini`) lists the commands to send and where the values are in the replies. omnirig-rs reads the same files and is meant to put the same bytes on the wire as the original, on any platform and without COM.

## Status

The repository is set up; the port has not started.

| Part | OmniRig source | State |
|---|---|---|
| Rig description parser | `RigCmds.pas` | not started |
| Value formats, commands, replies | `RigObj.pas` | not started |
| Queue, polling, timeouts | `CmdQue.pas`, `CustRig.pas` | not started |
| Split, simplex, receive and transmit frequency | `AutoRig.pas` | not started |
| Serial port and reply framing | `RigSett.pas`, `Lib/AlComPrt.pas` | not started |

Not ported: the COM automation interface and the settings window.

## Building

```sh
cargo test
scripts/fetch-reference.sh   # the OmniRig source the port follows, into reference/
```

## License

MPL-2.0, see [LICENSE](LICENSE). Where the code comes from and why it is under this license: [PROVENANCE.md](PROVENANCE.md).

omnirig-rs is not OmniRig and is not endorsed by its author.
