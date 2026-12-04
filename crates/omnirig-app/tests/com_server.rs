// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The COM server as its clients see it: this process creates
//! `OmniRig.OmniRigX` in the process of the program and uses it by the names
//! of its members, as a script does, and by its interfaces, as a compiled
//! program does.
//!
//! The test writes the registry entries of the server, takes them away at the
//! end and needs the window name of OmniRig for itself. So it runs only when
//! it is asked for, with `OMNIRIG_TEST_COM=1`, and not on a computer where
//! OmniRig is installed. `OMNIRIG_TEST_EXE` names another program file than
//! the one that was built with the test, to try a client and a server of
//! different word sizes.

#![cfg(windows)]
#![allow(non_snake_case)]

#[allow(dead_code)]
#[path = "../src/com/interfaces.rs"]
mod interfaces;
#[path = "../src/com/variant.rs"]
mod variant;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    DISP_E_MEMBERNOTFOUND, DISP_E_UNKNOWNNAME, E_NOTIMPL, LPARAM, VARIANT_FALSE, VARIANT_TRUE, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CLSIDFromProgID, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO,
    IConnectionPoint, IConnectionPointContainer, IDispatch, IDispatch_Impl, IDispatch_Vtbl, ITypeInfo,
};
use windows::Win32::System::Ole::{
    CONNECT_E_ADVISELIMIT, DISPID_PROPERTYPUT, IProvideClassInfo, QueryPathOfRegTypeLib, SafeArrayAccessData,
    SafeArrayCreateVector, SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_EMPTY, VT_I2, VT_I4, VT_VARIANT, VariantClear,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
use windows::core::{BSTR, GUID, IUnknown, Interface, PCWSTR, Result, implement, interface, w};

use interfaces::{
    CLSID_OMNIRIGX, DIID_IOMNIRIGX_EVENTS, EVENT_CUSTOM_REPLY, EVENT_PARAMS_CHANGE, EVENT_RIG_TYPE_CHANGE,
    EVENT_STATUS_CHANGE, EVENT_VISIBLE_CHANGE, IOmniRigX, IPortBits, IRigX, LIBID_OMNIRIG,
};
use variant::{byte_array, long, variant_bytes};

const TIMEOUT: Duration = Duration::from_secs(30);

// `OmniRig.ridl, RigParamX` and `RigStatusX`
const PM_FREQ: i32 = 0x2;
const PM_FREQA: i32 = 0x4;
const PM_FREQB: i32 = 0x8;
const PM_PITCH: i32 = 0x10;
const PM_VFOAA: i32 = 0x80;
const PM_VFOAB: i32 = 0x100;
const PM_SPLITON: i32 = 0x8000;
const PM_SPLITOFF: i32 = 0x1_0000;
const PM_RITON: i32 = 0x2_0000;
const PM_RITOFF: i32 = 0x4_0000;
const PM_XITOFF: i32 = 0x10_0000;
const PM_RX: i32 = 0x20_0000;
const PM_CW_U: i32 = 0x80_0000;
const PM_SSB_U: i32 = 0x200_0000;
const ST_NOTCONFIGURED: i32 = 0;
const ST_ONLINE: i32 = 4;

/// Waits until a condition holds.
fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < TIMEOUT, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---------------------------------------------------------------------------
// values

fn boolean(value: bool) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let content = &mut *variant.Anonymous.Anonymous;
        content.vt = VT_BOOL;
        content.Anonymous.boolVal = if value { VARIANT_TRUE } else { VARIANT_FALSE };
    }
    variant
}

fn text(value: &str) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let content = &mut *variant.Anonymous.Anonymous;
        content.vt = VT_BSTR;
        content.Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(value));
    }
    variant
}

/// What VBScript passes for `Array(&H46, &H41, &H3B)`: an array of variants
/// with small integers.
fn numbers(bytes: &[u8]) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let array = SafeArrayCreateVector(VT_VARIANT, 0, bytes.len() as u32);
        let mut data = null_mut();
        SafeArrayAccessData(array, &mut data).unwrap();
        for (index, &byte) in bytes.iter().enumerate() {
            let element = &mut *(*data.cast::<VARIANT>().add(index)).Anonymous.Anonymous;
            element.vt = VT_I2;
            element.Anonymous.iVal = i16::from(byte);
        }
        SafeArrayUnaccessData(array).unwrap();
        let content = &mut *variant.Anonymous.Anonymous;
        content.vt = VARENUM(VT_ARRAY.0 | VT_VARIANT.0);
        content.Anonymous.parray = array;
    }
    variant
}

fn as_long(value: &VARIANT) -> i32 {
    unsafe {
        let content = &value.Anonymous.Anonymous;
        assert_eq!(content.vt, VT_I4);
        content.Anonymous.lVal
    }
}

fn as_boolean(value: &VARIANT) -> bool {
    unsafe {
        let content = &value.Anonymous.Anonymous;
        assert_eq!(content.vt, VT_BOOL);
        content.Anonymous.boolVal.as_bool()
    }
}

fn as_text(mut value: VARIANT) -> String {
    unsafe {
        assert_eq!(value.Anonymous.Anonymous.vt, VT_BSTR);
        let text = value.Anonymous.Anonymous.Anonymous.bstrVal.to_string();
        VariantClear(&mut value).unwrap();
        text
    }
}

fn as_object(mut value: VARIANT) -> Object {
    unsafe {
        assert_eq!(value.Anonymous.Anonymous.vt, VT_DISPATCH);
        let object = (*value.Anonymous.Anonymous.Anonymous.pdispVal).clone().expect("an object");
        VariantClear(&mut value).unwrap();
        Object(object)
    }
}

// ---------------------------------------------------------------------------
// an object, used by the names of its members

struct Object(IDispatch);

impl Object {
    /// What `CreateObject("OmniRig.OmniRigX")` does.
    fn create() -> Object {
        unsafe {
            let class = CLSIDFromProgID(w!("OmniRig.OmniRigX")).expect("the class is registered");
            assert_eq!(class, CLSID_OMNIRIGX);
            Object(CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER).expect("the object of the server"))
        }
    }

    fn id(&self, name: &str) -> Result<i32> {
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut id = 0;
        unsafe { self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0x0400, &mut id)? };
        Ok(id)
    }

    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, mut arguments: Vec<VARIANT>) -> Result<VARIANT> {
        let id = self.id(name)?;
        // the last argument goes first
        arguments.reverse();
        let mut named = DISPID_PROPERTYPUT;
        let mut parameters =
            DISPPARAMS { rgvarg: arguments.as_mut_ptr(), cArgs: arguments.len() as u32, ..Default::default() };
        if flags == DISPATCH_PROPERTYPUT {
            parameters.rgdispidNamedArgs = &mut named;
            parameters.cNamedArgs = 1;
        }
        let mut result = VARIANT::default();
        let invoked =
            unsafe { self.0.Invoke(id, &GUID::zeroed(), 0x0400, flags, &parameters, Some(&mut result), None, None) };
        for argument in &mut arguments {
            unsafe { VariantClear(argument).unwrap() };
        }
        invoked.map(|()| result)
    }

    fn get(&self, name: &str) -> VARIANT {
        self.invoke(name, DISPATCH_PROPERTYGET, Vec::new()).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn put(&self, name: &str, value: VARIANT) {
        self.invoke(name, DISPATCH_PROPERTYPUT, vec![value]).unwrap_or_else(|error| panic!("{name}: {error}"));
    }

    fn call(&self, name: &str, arguments: Vec<VARIANT>) -> VARIANT {
        self.invoke(name, DISPATCH_METHOD, arguments).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn long(&self, name: &str) -> i32 {
        as_long(&self.get(name))
    }
}

// ---------------------------------------------------------------------------
// the events

/// An event as the sink got it.
#[derive(Debug, PartialEq, Eq)]
enum Fired {
    Visible,
    RigType(i32),
    Status(i32),
    Params(i32, i32),
    Custom(i32, Vec<u8>, Vec<u8>),
}

/// The events interface of the type library. Its methods are called through
/// `IDispatch::Invoke`, so it has none of its own.
#[interface("2219175F-E561-47E7-AD17-73C4D8891AA1")]
unsafe trait IOmniRigXEvents: IDispatch {}

#[implement(IOmniRigXEvents)]
struct Sink(Mutex<Sender<Fired>>);

impl IOmniRigXEvents_Impl for Sink_Impl {}

impl IDispatch_Impl for Sink_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _index: u32, _locale: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }

    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(
        &self,
        id: i32,
        _iid: *const GUID,
        _locale: u32,
        _flags: DISPATCH_FLAGS,
        parameters: *const DISPPARAMS,
        _result: *mut VARIANT,
        _exception: *mut EXCEPINFO,
        _bad_argument: *mut u32,
    ) -> Result<()> {
        let parameters = unsafe { &*parameters };
        // the arguments come with the last one first
        let argument = |index: u32| unsafe { &*parameters.rgvarg.add((parameters.cArgs - 1 - index) as usize) };
        let bytes = |index: u32| unsafe {
            let value = argument(index);
            // no bytes come as no value
            if value.Anonymous.Anonymous.vt == VT_EMPTY { Vec::new() } else { variant_bytes(value).expect("bytes") }
        };
        let fired = match (id, parameters.cArgs) {
            (EVENT_VISIBLE_CHANGE, 0) => Fired::Visible,
            (EVENT_RIG_TYPE_CHANGE, 1) => Fired::RigType(as_long(argument(0))),
            (EVENT_STATUS_CHANGE, 1) => Fired::Status(as_long(argument(0))),
            (EVENT_PARAMS_CHANGE, 2) => Fired::Params(as_long(argument(0)), as_long(argument(1))),
            (EVENT_CUSTOM_REPLY, 3) => Fired::Custom(as_long(argument(0)), bytes(1), bytes(2)),
            _ => return Err(DISP_E_MEMBERNOTFOUND.into()),
        };
        let _ = self.0.lock().unwrap().send(fired);
        Ok(())
    }
}

/// A connection to the events of an object.
struct Events {
    point: IConnectionPoint,
    cookie: u32,
    fired: Receiver<Fired>,
}

impl Events {
    fn connect(object: &Object) -> Events {
        let (sender, fired) = channel();
        let sink: IOmniRigXEvents = Sink(Mutex::new(sender)).into();
        let sink: IUnknown = sink.cast().unwrap();
        unsafe {
            let container: IConnectionPointContainer = object.0.cast().expect("IConnectionPointContainer");
            let point = container.FindConnectionPoint(&DIID_IOMNIRIGX_EVENTS).expect("the connection point");
            assert_eq!(point.GetConnectionInterface().unwrap(), DIID_IOMNIRIGX_EVENTS);
            let cookie = point.Advise(&sink).expect("Advise");
            // an object of OmniRig has one sink
            assert_eq!(point.Advise(&sink).unwrap_err().code(), CONNECT_E_ADVISELIMIT);
            Events { point, cookie, fired }
        }
    }

    /// Waits for an event, passing over the others.
    fn expect(&self, what: &str, wanted: impl Fn(&Fired) -> bool) -> Fired {
        let start = Instant::now();
        loop {
            let left = TIMEOUT.checked_sub(start.elapsed()).unwrap_or_else(|| panic!("waited too long for {what}"));
            match self.fired.recv_timeout(left) {
                Ok(fired) if wanted(&fired) => return fired,
                Ok(_) => {}
                Err(_) => panic!("waited too long for {what}"),
            }
        }
    }

    /// The events that have come and were not asked for yet.
    fn pending(&self) -> Vec<Fired> {
        self.fired.try_iter().collect()
    }

    fn disconnect(self) {
        unsafe { self.point.Unadvise(self.cookie).expect("Unadvise") };
    }
}

// ---------------------------------------------------------------------------
// the program

/// The program file to test.
fn program() -> PathBuf {
    std::env::var_os("OMNIRIG_TEST_EXE").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_omnirig")), PathBuf::from)
}

fn window_exists() -> bool {
    unsafe { FindWindowW(w!("TApplication"), w!("Omni-Rig")).is_ok_and(|window| !window.is_invalid()) }
}

/// The registry entries of the server, for the time of the test.
struct Registered(PathBuf);

impl Registered {
    fn new(program: &Path) -> Registered {
        assert!(Command::new(program).arg("/regserver").status().unwrap().success(), "omnirig /regserver");
        Registered(program.to_path_buf())
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        // a program that a failed test has left is asked to end
        unsafe {
            if let Ok(window) = FindWindowW(w!("TApplication"), w!("Omni-Rig")) {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        let _ = Command::new(&self.0).arg("/unregserver").status();
    }
}

/// A program that the test has started.
struct Server {
    child: Child,
    log: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        if std::thread::panicking() {
            // an exception of Windows, 0xC0000005 for one, is in the code
            match self.child.try_wait() {
                Ok(Some(status)) => eprintln!("--- the server has ended: {status:?}"),
                _ => eprintln!("--- the server runs"),
            }
            let _ = self.child.kill();
            eprintln!("--- the log of the server\n{}", std::fs::read_to_string(&self.log).unwrap_or_default());
        }
    }
}

#[test]
fn a_client_in_another_process() {
    if std::env::var_os("OMNIRIG_TEST_COM").is_none() {
        eprintln!("skipped: it changes the registry, set OMNIRIG_TEST_COM=1 to run it");
        return;
    }
    let program = program();
    let folder = std::env::temp_dir().join(format!("omnirig-com-test-{}", std::process::id()));
    // what an earlier run has left, its log above all, must not be taken for this run
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    assert!(!window_exists(), "OmniRig runs already");

    let registered = Registered::new(&program);
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
    with_a_simulated_radio(&program, &folder);
    started_by_com();
    drop(registered);
    unsafe {
        assert!(CLSIDFromProgID(w!("OmniRig.OmniRigX")).is_err(), "omnirig /unregserver");
        assert!(QueryPathOfRegTypeLib(&LIBID_OMNIRIG, 1, 0, 0).is_err(), "omnirig /unregserver: the type library");
        CoUninitialize();
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// A server with a radio: every member of the three interfaces, the events
/// and two clients at once.
fn with_a_simulated_radio(program: &Path, folder: &Path) {
    let ini = folder.join("OmniRig.ini");
    std::fs::write(&ini, "[RIG1]\r\nRigType=TS-480\r\nPort=1\r\nPollMs=100\r\nTimeoutMs=1000\r\n[Debug]\r\nLog=1\r\n")
        .unwrap();
    let child = Command::new(program).arg("--config").arg(&ini).args(["--sim-radio", "-Embedding"]).spawn().unwrap();
    let mut server = Server { child, log: folder.join("OmniRig.log") };
    wait("the server to start", || {
        std::fs::read_to_string(&server.log).is_ok_and(|log| log.contains("COM server started"))
    });

    {
        let omni_rig = Object::create();
        by_names(&omni_rig);
        by_interfaces(&omni_rig);
        two_clients(&omni_rig);
        if std::env::var_os("OMNIRIG_TEST_WINDOW").is_some() {
            the_window(&omni_rig);
        }
    }
    wait("the server to end with its last client", || server.child.try_wait().unwrap().is_some());
    assert!(std::fs::read_to_string(&server.log).unwrap().contains("Omni-Rig stopped"));
}

/// As a script uses the object.
fn by_names(omni_rig: &Object) {
    assert_eq!(omni_rig.long("InterfaceVersion"), 0x0101);
    assert_eq!(omni_rig.long("SoftwareVersion"), 0x0001_0014);
    assert!(!as_boolean(&omni_rig.get("DialogVisible")));
    // the case of a name does not matter, and a name that is not there is an error
    assert_eq!(omni_rig.long("interfaceVERSION"), 0x0101);
    assert_eq!(omni_rig.id("Rig3").unwrap_err().code(), DISP_E_UNKNOWNNAME);
    // the numbers of the members are those of the type library
    assert_eq!(
        ["InterfaceVersion", "SoftwareVersion", "Rig1", "Rig2", "DialogVisible"].map(|name| omni_rig.id(name).unwrap()),
        [1, 2, 3, 4, 5]
    );

    let events = Events::connect(omni_rig);
    let rig = as_object(omni_rig.get("Rig1"));
    let rig2 = as_object(omni_rig.get("Rig2"));
    assert_eq!(rig.id("PortBits").unwrap(), 0x1A);
    assert_eq!(as_text(rig.get("RigType")), "TS-480");
    assert_eq!(as_text(rig2.get("RigType")), "NONE");
    assert_eq!(rig2.long("Status"), ST_NOTCONFIGURED);
    assert_eq!(as_text(rig2.get("StatusStr")), "Rig is not configured");
    assert_eq!((rig2.long("Freq"), rig2.long("ReadableParams")), (0, 0));

    wait("the rig to come on line", || rig.long("Status") == ST_ONLINE);
    assert_eq!(as_text(rig.get("StatusStr")), "On-line");
    wait("the first values of the radio", || rig.long("FreqB") == 7_030_000 && rig.long("Mode") == PM_SSB_U);
    assert_eq!((rig.long("Freq"), rig.long("FreqA")), (14_074_000, 14_074_000));
    assert_eq!((rig.long("Vfo"), rig.long("Split")), (PM_VFOAA, PM_SPLITOFF));
    assert_eq!((rig.long("Rit"), rig.long("Xit"), rig.long("Tx")), (PM_RITOFF, PM_XITOFF, PM_RX));
    assert_eq!((rig.long("RitOffset"), rig.long("Pitch")), (0, 0));
    assert_eq!(as_long(&rig.call("GetRxFrequency", Vec::new())), 14_074_000);
    assert_eq!(as_long(&rig.call("GetTxFrequency", Vec::new())), 14_074_000);
    assert_eq!(as_long(&rig.call("FrequencyOfTone", vec![long(1500)])), 14_075_500);

    let readable = rig.long("ReadableParams");
    let writeable = rig.long("WriteableParams");
    assert_eq!(readable & (PM_FREQ | PM_FREQA | PM_FREQB | PM_PITCH), PM_FREQ | PM_FREQA | PM_FREQB);
    assert_eq!(writeable & (PM_FREQ | PM_FREQA | PM_FREQB | PM_CW_U), PM_FREQA | PM_FREQB | PM_CW_U);
    assert!(as_boolean(&rig.call("IsParamReadable", vec![long(PM_FREQ)])));
    assert!(!as_boolean(&rig.call("IsParamReadable", vec![long(PM_PITCH)])));
    assert!(as_boolean(&rig.call("IsParamWriteable", vec![long(PM_FREQA)])));
    assert!(!as_boolean(&rig.call("IsParamWriteable", vec![long(PM_FREQ)])));

    // a value is set, the radio takes it, and the client is told
    let _ = events.pending();
    rig.put("FreqA", long(7_010_000));
    events.expect(
        "ParamsChange with the frequency",
        |fired| matches!(fired, Fired::Params(1, params) if params & PM_FREQA != 0),
    );
    wait("the frequency", || (rig.long("FreqA"), rig.long("Freq")) == (7_010_000, 7_010_000));
    rig.put("Mode", long(PM_CW_U));
    events.expect(
        "ParamsChange with the mode",
        |fired| matches!(fired, Fired::Params(1, params) if params & PM_CW_U != 0),
    );
    assert_eq!(rig.long("Mode"), PM_CW_U);
    rig.put("Rit", long(PM_RITON));
    wait("RIT", || rig.long("Rit") == PM_RITON);
    rig.call("ClearRit", Vec::new());

    rig.call("SetSplitMode", vec![long(7_011_000), long(7_021_000)]);
    wait("the split mode", || {
        as_long(&rig.call("GetRxFrequency", Vec::new())) == 7_011_000
            && as_long(&rig.call("GetTxFrequency", Vec::new())) == 7_021_000
    });
    assert_eq!((rig.long("Vfo"), rig.long("Split")), (PM_VFOAB, PM_SPLITON));
    rig.call("SetSimplexMode", vec![long(14_025_000)]);
    wait("the simplex mode", || {
        (rig.long("Split"), rig.long("Rit"), rig.long("Freq")) == (PM_SPLITOFF, PM_RITOFF, 14_025_000)
    });

    // a command of the client's own: bytes with the end of the reply, then text with its length
    rig.call("SendCustomCommand", vec![byte_array(b"FA;"), long(0), byte_array(b";")]);
    let reply = events.expect("CustomReply", |fired| matches!(fired, Fired::Custom(..)));
    assert_eq!(reply, Fired::Custom(1, b"FA;".to_vec(), b"FA00014025000;".to_vec()));
    rig.call("SendCustomCommand", vec![text("FB;"), long(14), text("")]);
    let reply = events.expect("CustomReply", |fired| matches!(fired, Fired::Custom(..)));
    assert_eq!(reply, Fired::Custom(1, b"FB;".to_vec(), b"FB00007021000;".to_vec()));
    // numbers in an array, as from a script, which OmniRig passes over
    rig.call("SendCustomCommand", vec![numbers(b"FA;"), long(0), numbers(b";")]);
    let reply = events.expect("CustomReply", |fired| matches!(fired, Fired::Custom(..)));
    assert_eq!(reply, Fired::Custom(1, b"FA;".to_vec(), b"FA00014025000;".to_vec()));
    // what is none of these is no command
    rig.call("SendCustomCommand", vec![long(5), long(0), text("")]);

    let bits = as_object(rig.get("PortBits"));
    assert!(as_boolean(&bits.call("Lock", Vec::new())));
    for value in [false, true] {
        bits.put("Rts", boolean(value));
        bits.put("Dtr", boolean(!value));
        assert_eq!((as_boolean(&bits.get("Rts")), as_boolean(&bits.get("Dtr"))), (value, !value));
    }
    assert!(!as_boolean(&bits.get("Cts")) && !as_boolean(&bits.get("Dsr")));
    bits.call("Unlock", Vec::new());

    events.disconnect();
}

/// As a compiled program uses the object: Windows carries the calls of the
/// interfaces between the processes by the registered type library.
fn by_interfaces(omni_rig: &Object) {
    let events = Events::connect(omni_rig);
    unsafe {
        let omni_rig: IOmniRigX = omni_rig.0.cast().expect("IOmniRigX");
        let mut version = 0;
        omni_rig.InterfaceVersion(&mut version).ok().unwrap();
        assert_eq!(version, 0x0101);
        let mut visible = VARIANT_TRUE;
        omni_rig.DialogVisible(&mut visible).ok().unwrap();
        assert_eq!(visible, VARIANT_FALSE);
        // the description of the class, which names the events interface
        let class = omni_rig.cast::<IProvideClassInfo>().expect("IProvideClassInfo").GetClassInfo().unwrap();
        let attributes = class.GetTypeAttr().unwrap();
        assert_eq!((*attributes).guid, CLSID_OMNIRIGX);
        class.ReleaseTypeAttr(attributes);

        let mut rig = null_mut();
        omni_rig.Rig1(&mut rig).ok().unwrap();
        let rig = IRigX::from_raw(rig);
        let (mut rig_type, mut status) = (BSTR::new(), BSTR::new());
        rig.RigType(&mut rig_type).ok().unwrap();
        rig.StatusStr(&mut status).ok().unwrap();
        assert_eq!((rig_type.to_string(), status.to_string()), ("TS-480".to_string(), "On-line".to_string()));
        let mut readable = VARIANT_FALSE;
        rig.IsParamReadable(PM_FREQA, &mut readable).ok().unwrap();
        assert_eq!(readable, VARIANT_TRUE);

        rig.SetFreqB(7_040_000).ok().unwrap();
        let mut frequency = 0;
        wait("the frequency of VFO B", || {
            rig.FreqB(&mut frequency).ok().unwrap();
            frequency == 7_040_000
        });
        rig.SetSplitMode(14_030_000, 14_040_000).ok().unwrap();
        wait("the transmit frequency", || {
            rig.GetTxFrequency(&mut frequency).ok().unwrap();
            frequency == 14_040_000
        });
        rig.SetVfo(PM_VFOAA).ok().unwrap();
        let mut split = 0;
        wait("the end of the split mode", || {
            rig.Split(&mut split).ok().unwrap();
            split == PM_SPLITOFF
        });
        rig.FrequencyOfTone(600, &mut frequency).ok().unwrap();
        assert_eq!(frequency, 14_030_600);

        // the values of a command are the caller's: the server leaves them as they are
        let mut command = byte_array(b"FA;");
        rig.SendCustomCommand(std::ptr::read(&command), 14, VARIANT::default()).ok().unwrap();
        assert_eq!(variant_bytes(&command).unwrap(), b"FA;");
        VariantClear(&mut command).unwrap();
        let reply = events.expect("CustomReply", |fired| matches!(fired, Fired::Custom(..)));
        assert_eq!(reply, Fired::Custom(1, b"FA;".to_vec(), b"FA00014030000;".to_vec()));

        let mut bits = null_mut();
        rig.PortBits(&mut bits).ok().unwrap();
        let bits = IPortBits::from_raw(bits);
        let mut value = VARIANT_FALSE;
        bits.Lock(&mut value).ok().unwrap();
        assert_eq!(value, VARIANT_TRUE);
        bits.SetRts(VARIANT_TRUE).ok().unwrap();
        bits.Rts(&mut value).ok().unwrap();
        assert_eq!(value, VARIANT_TRUE);
        bits.Unlock().ok().unwrap();
    }
    events.disconnect();
}

/// A second client gets an object of its own in the same program. Both hear
/// about the rig; the reply to a command goes to the one that sent it.
fn two_clients(first: &Object) {
    let second = Object::create();
    let first_events = Events::connect(first);
    let second_events = Events::connect(&second);
    let rig = as_object(second.get("Rig1"));
    assert_eq!(rig.long("Status"), ST_ONLINE);

    rig.put("FreqA", long(21_074_000));
    let frequency = |fired: &Fired| matches!(fired, Fired::Params(1, params) if params & PM_FREQA != 0);
    first_events.expect("ParamsChange at the first client", frequency);
    second_events.expect("ParamsChange at the second client", frequency);

    rig.call("SendCustomCommand", vec![byte_array(b"FA;"), long(14), byte_array(b"")]);
    let reply = second_events.expect("CustomReply at the second client", |fired| matches!(fired, Fired::Custom(..)));
    assert_eq!(reply, Fired::Custom(1, b"FA;".to_vec(), b"FA00021074000;".to_vec()));
    // time for an event that must not come
    std::thread::sleep(Duration::from_millis(500));
    assert!(!first_events.pending().iter().any(|fired| matches!(fired, Fired::Custom(..))));

    // the port lines that one client has locked do not change for the other
    let first_bits = as_object(as_object(first.get("Rig1")).get("PortBits"));
    let second_bits = as_object(rig.get("PortBits"));
    assert!(as_boolean(&first_bits.call("Lock", Vec::new())));
    assert!(!as_boolean(&second_bits.call("Lock", Vec::new())));
    let rts = as_boolean(&first_bits.get("Rts"));
    second_bits.put("Rts", boolean(!rts));
    assert_eq!(as_boolean(&first_bits.get("Rts")), rts);
    first_bits.call("Unlock", Vec::new());
    assert!(as_boolean(&second_bits.call("Lock", Vec::new())));
    second_bits.call("Unlock", Vec::new());

    first_events.disconnect();
    second_events.disconnect();
}

/// `DialogVisible` shows and hides the settings window.
fn the_window(omni_rig: &Object) {
    let events = Events::connect(omni_rig);
    omni_rig.put("DialogVisible", boolean(true));
    events.expect("VisibleChange", |fired| *fired == Fired::Visible);
    assert!(as_boolean(&omni_rig.get("DialogVisible")));
    omni_rig.put("DialogVisible", boolean(false));
    events.expect("VisibleChange", |fired| *fired == Fired::Visible);
    assert!(!as_boolean(&omni_rig.get("DialogVisible")));
    events.disconnect();
}

/// No program runs: Windows starts it for the client, and it ends when the
/// client lets its object go. It runs with the settings of the user, so only
/// what does not depend on them is looked at.
fn started_by_com() {
    wait("the first program to go", || !window_exists());
    {
        let omni_rig = Object::create();
        assert!(window_exists());
        assert_eq!(omni_rig.long("InterfaceVersion"), 0x0101);
        assert!(!as_boolean(&omni_rig.get("DialogVisible")));
        // a rig that the client keeps holds the program
        let rig = as_object(omni_rig.get("Rig2"));
        drop(omni_rig);
        std::thread::sleep(Duration::from_secs(1));
        assert!(rig.long("Status") >= 0);
    }
    wait("the program to end with its last client", || !window_exists());
}
