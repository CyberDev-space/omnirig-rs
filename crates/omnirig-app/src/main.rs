// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, OmniRig.dpr and Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Omni-Rig: the engine of OmniRig 1.20 with its settings window and, on
//! Windows, its COM server and an icon in the notification area.

// a program with a window: Windows gives it no console
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
#[cfg(windows)]
mod com;
mod config;
mod rigs;
#[cfg(windows)]
mod shell;
mod window;

use std::path::PathBuf;
use std::process::ExitCode;

use app::{App, Command, Options};
use window::{Outcome, Picture};

const USAGE: &str = "\
Usage: omnirig [options]

  /regserver        Windows: write the registry entries of the COM server and end
  /unregserver      Windows: take them away and end
  --config <file>   the settings file to use
  --sim-radio       RIG 1 talks to a simulated TS-480 and not to a serial port
  --picture <file>  save a picture of the settings window as PNG and end;
                    with --tab <1|2|3> and --theme <light|dark>
  -h, --help        this text
  -V, --version     the version
";

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    /// `/regserver` is true, `/unregserver` false
    register: Option<bool>,
    /// `-Embedding` or `/Automation`: COM starts the program for a client
    automation: bool,
    config: Option<PathBuf>,
    sim_radio: bool,
    picture: Option<Picture>,
    /// text to print before ending
    print: Option<String>,
}

/// `ComServ.pas`: the switches of a COM server start with `-` or `/` and are
/// not case sensitive. What is not known is passed over, so that the program
/// starts whatever a client adds.
fn parse_args(args: impl Iterator<Item = String>) -> Args {
    let args: Vec<String> = args.collect();
    let mut parsed = Args::default();
    let (mut tab, mut theme) = (0, None);
    let mut index = 0;
    let value = |index: &mut usize| {
        *index += 1;
        args.get(*index).cloned().unwrap_or_default()
    };
    while index < args.len() {
        let switch = args[index].trim_start_matches(['-', '/']).to_ascii_lowercase();
        match switch.as_str() {
            "regserver" => parsed.register = Some(true),
            "unregserver" => parsed.register = Some(false),
            "embedding" | "automation" => parsed.automation = true,
            "config" => parsed.config = Some(value(&mut index).into()),
            "sim-radio" => parsed.sim_radio = true,
            "picture" => parsed.picture = Some(Picture { file: value(&mut index).into(), ..Default::default() }),
            "tab" => tab = value(&mut index).parse::<usize>().map_or(0, |tab| tab.clamp(1, 3) - 1),
            "theme" => theme = Some(value(&mut index) == "dark"),
            "h" | "help" => parsed.print = Some(USAGE.to_string()),
            "v" | "version" => parsed.print = Some(format!("omnirig {}\n", env!("CARGO_PKG_VERSION"))),
            _ => {}
        }
        index += 1;
    }
    if let Some(picture) = &mut parsed.picture {
        (picture.tab, picture.dark) = (tab, theme);
    }
    parsed
}

fn main() -> ExitCode {
    let args = parse_args(std::env::args().skip(1));
    if let Some(text) = &args.print {
        print!("{text}");
        return ExitCode::SUCCESS;
    }

    #[cfg(windows)]
    {
        if let Some(register) = args.register {
            return if com::register_command(register) { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        if shell::show_other_instance() {
            return ExitCode::SUCCESS;
        }
    }

    let ini_path = args.config.unwrap_or_else(|| config::dir().join("OmniRig.ini"));
    let (app, commands) = App::start(Options { ini_path, automation: args.automation, sim_radio: args.sim_radio });
    let shared = &app.shared;
    #[cfg(windows)]
    let (shell, server) = (shell::start(shared), com::start(shared));

    // `Main.pas, TMainForm.FormCreate`: a program that a client started keeps its window hidden
    let mut show = !args.automation;
    loop {
        if show {
            shared.set_visible(true);
            let outcome = window::run(shared, &commands, args.picture.as_ref());
            shared.set_visible(false);
            match outcome {
                Ok(Outcome::Closed) => {}
                Ok(Outcome::Exit) => break,
                Err(error) => {
                    shared.log(&format!("{{!}}The settings window: {error}"));
                    eprintln!("The settings window: {error}");
                }
            }
            // only Windows has the icon in the notification area to come back by
            if !cfg!(windows) {
                break;
            }
        }
        match commands.recv() {
            Ok(Command::Show) => show = true,
            Ok(Command::Hide) => show = false,
            Ok(Command::Exit) | Err(_) => break,
        }
    }

    #[cfg(windows)]
    {
        shell.stop();
        server.stop(shared);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Args {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn the_command_line() {
        assert_eq!(args(&[]), Args::default());
        // as COM and installers write the switches of a Delphi server
        assert!(args(&["-Embedding"]).automation);
        assert!(args(&["/Automation"]).automation);
        assert_eq!(args(&["/REGSERVER"]).register, Some(true));
        assert_eq!(args(&["-unregserver"]).register, Some(false));
        // what is not known does not stop the program
        assert_eq!(args(&["/whatever", "x"]), Args::default());

        let parsed = args(&["--config", "/tmp/x.ini", "--sim-radio", "-Embedding"]);
        assert_eq!(parsed.config, Some("/tmp/x.ini".into()));
        assert!(parsed.sim_radio && parsed.automation);

        let picture = args(&["--theme", "dark", "--picture", "a.png", "--tab", "3"]).picture.unwrap();
        assert_eq!(picture, Picture { file: "a.png".into(), tab: 2, dark: Some(true) });
        assert!(args(&["--help"]).print.unwrap().starts_with("Usage"));
        assert!(args(&["-V"]).print.unwrap().starts_with("omnirig "));
    }

    /// Windows shows the version of the program file from `res/omnirig.rc`,
    /// where it is written by hand. It has to be the version of the crate,
    /// which a release is named after.
    #[test]
    fn the_version_resource_follows_the_crate() {
        let rc = include_str!("../res/omnirig.rc");
        let version = env!("CARGO_PKG_VERSION");
        let numbers = version.replace('.', ",");
        for line in [
            format!("FILEVERSION {numbers},0"),
            format!("PRODUCTVERSION {numbers},0"),
            format!("VALUE \"FileVersion\", \"{version}\""),
            format!("VALUE \"ProductVersion\", \"{version}\""),
        ] {
            assert!(rc.contains(&line), "res/omnirig.rc has no `{line}`");
        }
    }
}
