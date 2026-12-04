// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Puts the rig descriptions of `rigs/` into the program and, for Windows,
//! the resources of `res/`: the icon and the type library of the COM server.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let rigs = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../rigs").canonicalize().unwrap();
    println!("cargo:rerun-if-changed={}", rigs.display());

    let mut files: Vec<PathBuf> = fs::read_dir(&rigs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini")))
        .collect();
    files.sort();

    let mut code = String::from("pub static RIGS: &[(&str, &[u8])] = &[\n");
    for path in files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        code.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", path.display().to_string()));
    }
    code.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("rigs.rs"), code).unwrap();

    println!("cargo:rerun-if-changed=res");
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // for the tests too: they load the type library from their own executable
        embed_resource::compile_for_everything("res/omnirig.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
