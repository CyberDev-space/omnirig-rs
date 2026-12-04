// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The registry entries by which Windows finds the COM server.
//!
//! They are the ones that the Delphi run-time library writes for OmniRig:
//! the class `OmniRig.OmniRigX` with the path of the program, and the type
//! library, which also registers the interfaces. `RigX` and `PortBits` are
//! internal classes (`ciInternal`) and have no entries.

use std::fmt;

use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Com::{ITypeLib, SYS_WIN32};
use windows::Win32::System::Ole::{
    RegisterTypeLib, RegisterTypeLibForUser, UnRegisterTypeLib, UnRegisterTypeLibForUser,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows::core::{Error, PCWSTR, Result};

use super::exe_path;
use super::interfaces::LIBID_OMNIRIG;

const CLASS_ID: &str = "{0839E8C6-ED30-4950-8087-966F970F0CAE}";
const LIBRARY_ID: &str = "{4FE359C5-A58F-459D-BE95-CA559FB4F270}";
const PROG_ID: &str = "OmniRig.OmniRigX";
const DESCRIPTION: &str = "OmniRigX Object";

/// Whom the server is registered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Machine,
    User,
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Scope::Machine => "for all users",
            Scope::User => "for this user",
        })
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn check(error: WIN32_ERROR) -> Result<()> {
    if error == ERROR_SUCCESS { Ok(()) } else { Err(Error::from(error.to_hresult())) }
}

/// Sets the default value of a key under `Software\Classes`.
fn set(root: HKEY, key: &str, value: &str) -> Result<()> {
    let key = wide(&format!(r"Software\Classes\{key}"));
    let value = wide(value);
    let mut handle = HKEY::default();
    unsafe {
        check(RegCreateKeyExW(
            root,
            PCWSTR(key.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut handle,
            None,
        ))?;
        let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2);
        let result = check(RegSetValueExW(handle, PCWSTR::null(), None, REG_SZ, Some(bytes)));
        let _ = RegCloseKey(handle);
        result
    }
}

/// The entries for the class and for the type library: for all users if the
/// program may write there, as OmniRig does it, and else for this user.
///
/// An entry for this user is not seen by a client that runs as
/// administrator. For such clients, run `omnirig.exe /regserver` as
/// administrator once.
pub fn register(library: &ITypeLib) -> Result<Scope> {
    let exe = exe_path();
    let path = String::from_utf16_lossy(&exe[..exe.len() - 1]);
    let class = format!(r"CLSID\{CLASS_ID}");
    let entries = [
        (class.clone(), DESCRIPTION.to_string()),
        (format!(r"{class}\LocalServer32"), format!("\"{path}\"")),
        (format!(r"{class}\ProgID"), PROG_ID.to_string()),
        (format!(r"{class}\Version"), "1.0".to_string()),
        (format!(r"{class}\TypeLib"), LIBRARY_ID.to_string()),
        (PROG_ID.to_string(), DESCRIPTION.to_string()),
        (format!(r"{PROG_ID}\Clsid"), CLASS_ID.to_string()),
    ];
    let write = |scope: Scope| -> Result<Scope> {
        let root = if scope == Scope::Machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        for (key, value) in &entries {
            set(root, key, value)?;
        }
        unsafe {
            match scope {
                Scope::Machine => RegisterTypeLib(library, PCWSTR(exe.as_ptr()), PCWSTR::null())?,
                Scope::User => RegisterTypeLibForUser(library, PCWSTR(exe.as_ptr()), PCWSTR::null())?,
            }
        }
        Ok(scope)
    };
    write(Scope::Machine).or_else(|_| write(Scope::User))
}

/// Takes the entries away, wherever they are and whatever program they name.
pub fn unregister() {
    unsafe {
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            for key in [format!(r"CLSID\{CLASS_ID}"), PROG_ID.to_string()] {
                let key = wide(&format!(r"Software\Classes\{key}"));
                let _ = RegDeleteTreeW(root, PCWSTR(key.as_ptr()));
            }
        }
        // The type library of OmniRig 1.20 is one for 32-bit Windows, and
        // Windows registers it as such for the 64-bit program too.
        let _ = UnRegisterTypeLib(&LIBID_OMNIRIG, 1, 0, 0, SYS_WIN32);
        let _ = UnRegisterTypeLibForUser(&LIBID_OMNIRIG, 1, 0, 0, SYS_WIN32);
    }
}
