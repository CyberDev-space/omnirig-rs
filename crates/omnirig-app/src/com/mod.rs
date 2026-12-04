// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, AutoApp.pas, AutoRig.pas and AutoPort.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The COM server of OmniRig: the object `OmniRig.OmniRigX` that client
//! programs create, its two rigs, their port bits and its events.
//!
//! The type library of OmniRig 1.20 is built into the program. `IDispatch` is
//! answered from it, as Delphi's `TAutoObject` does, so a script sees the
//! names and numbers of the original. Windows marshals the calls of programs
//! that use the interfaces directly from the same library.
//!
//! OmniRig serves its objects on its main thread, between the messages of its
//! window. Here they live in the multithreaded apartment: a call comes on a
//! thread of COM and takes the lock of the rigs, and the events leave from a
//! thread of their own, so a client that does not answer cannot stop the rigs.

#![allow(non_snake_case)]

pub mod interfaces;
pub mod registry;
pub mod variant;

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use omnirig::{Rig, RigEvent, RigParam, omni};
use windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, DISP_E_BADINDEX, E_NOTIMPL, E_POINTER, S_FALSE, S_OK, TYPE_E_CANTLOADLIBRARY, VARIANT_BOOL,
    VARIANT_FALSE, VARIANT_TRUE,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject, CoRevokeClassObject,
    CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPPARAMS, EXCEPINFO, IClassFactory, IClassFactory_Impl,
    IConnectionPoint, IConnectionPoint_Impl, IConnectionPointContainer, IConnectionPointContainer_Impl, IDispatch,
    IDispatch_Impl, IEnumConnectionPoints, IEnumConnectionPoints_Impl, IEnumConnections, ITypeInfo, ITypeLib,
    REGCLS_MULTIPLEUSE,
};
use windows::Win32::System::Ole::{
    CONNECT_E_ADVISELIMIT, CONNECT_E_CANNOTCONNECT, CONNECT_E_NOCONNECTION, IProvideClassInfo, IProvideClassInfo_Impl,
    LoadTypeLibEx, REGKIND_NONE,
};
use windows::Win32::System::Variant::{VARIANT, VT_EMPTY, VT_ERROR, VT_NULL, VariantClear};
use windows::core::{
    BOOL, BSTR, Error, GUID, HRESULT, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement,
};

use self::interfaces::{
    CLSID_OMNIRIGX, DIID_IOMNIRIGX_EVENTS, EVENT_CUSTOM_REPLY, EVENT_PARAMS_CHANGE, EVENT_RIG_TYPE_CHANGE,
    EVENT_STATUS_CHANGE, EVENT_VISIBLE_CHANGE, IOmniRigX, IOmniRigX_Impl, IPortBits, IPortBits_Impl, IRigX, IRigX_Impl,
};
use self::variant::{byte_array, long, variant_bytes};
use crate::app::{Command, OMNIRIG_VERSION, Shared, lock};

/// `AutoApp.pas, TOmniRigX.Get_InterfaceVersion`: 1.1, with the port bits.
const INTERFACE_VERSION: i32 = 0x0101;
/// `Main.pas, TMainForm.GetVersion`: the version of the program file, the
/// major number in the high word.
const SOFTWARE_VERSION: i32 = (OMNIRIG_VERSION.0 as i32) << 16 | OMNIRIG_VERSION.1 as i32;
/// The one connection that an object takes has this number.
const COOKIE: u32 = 1;

/// What the clients are told. `AutoApp.pas` has a procedure for each.
pub enum Event {
    VisibleChange,
    RigTypeChange(i32),
    StatusChange(i32),
    ParamsChange(i32, i32),
    CustomReply { rig_number: i32, sender: usize, command: Vec<u8>, reply: Vec<u8> },
}

/// What the COM objects of all clients share.
#[derive(Default)]
pub struct Hub {
    /// `AutoApp.pas, ObjList`: the objects that clients hold, the newest last
    clients: Mutex<Vec<Arc<Client>>>,
    events: Mutex<Option<Sender<Event>>>,
    /// `ComServer.ObjectCount`: the objects that clients hold and their locks
    objects: AtomicUsize,
    last_id: AtomicUsize,
    /// the client that has locked the control lines of each rig
    port_owners: Mutex<[Option<usize>; 2]>,
}

impl Hub {
    pub fn notify(&self, event: Event) {
        if let Some(events) = &*lock(&self.events) {
            let _ = events.send(event);
        }
    }

    /// `AutoApp.pas, ComNotifyRigType`, `ComNotifyStatus`, `ComNotifyParams`
    /// and `ComNotifyCustom`.
    pub fn rig_event(&self, rig_number: usize, event: RigEvent) {
        let rig_number = rig_number as i32;
        match event {
            RigEvent::RigTypeChange => {
                self.notify(Event::RigTypeChange(rig_number));
                // "rig type changed, client must re-read rig status"
                self.notify(Event::StatusChange(rig_number));
            }
            RigEvent::StatusChange => self.notify(Event::StatusChange(rig_number)),
            RigEvent::ParamsChange(params) => self.notify(Event::ParamsChange(rig_number, params)),
            RigEvent::CustomReply { sender, command, reply } => {
                self.notify(Event::CustomReply { rig_number, sender, command, reply });
            }
        }
    }

    /// How many objects `OmniRigX` the clients hold: about the number of
    /// programs that use this one.
    pub fn clients(&self) -> usize {
        lock(&self.clients).len()
    }

    fn object_created(&self) {
        self.objects.fetch_add(1, Ordering::SeqCst);
    }

    /// `AutoApp.pas, TOmniRigX.CheckShutdown`, for `ComServer.OnLastRelease`:
    /// a program that a client started ends with its last client. OmniRig
    /// also ends when its window is hidden; this one has an icon in the
    /// notification area and stays there.
    fn object_released(&self, shared: &Shared) {
        if self.objects.fetch_sub(1, Ordering::SeqCst) == 1 && shared.automation {
            shared.send(Command::Exit);
        }
    }
}

/// An object that a client may hold. `ComServer.ObjectCount` counts every one
/// of them: a client may keep a rig or its port bits after it has let go of
/// the object that it created, and the program runs for it on.
struct Counted(Arc<Shared>);

impl Counted {
    fn new(shared: &Arc<Shared>) -> Counted {
        shared.com.object_created();
        Counted(shared.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.com.object_released(&self.0);
    }
}

/// The object that one client created, as its rigs and its connection point
/// see it.
struct Client {
    /// what the rigs know the sender of a custom command by
    id: usize,
    shared: Arc<Shared>,
    /// `TOmniRigX.FEvents`: where the events of this client go
    sink: Mutex<Option<Sink>>,
}

/// The events interface of a client: a proxy that any thread of the
/// multithreaded apartment may call.
#[derive(Clone)]
struct Sink(IDispatch);
// SAFETY: the pointer is taken and used in the multithreaded apartment only,
// where COM lets every thread use an interface pointer.
unsafe impl Send for Sink {}

/// Writes a result where the caller wants it.
unsafe fn put<T>(to: *mut T, value: T) -> HRESULT {
    if to.is_null() {
        return E_POINTER;
    }
    unsafe { to.write(value) };
    S_OK
}

fn variant_bool(value: bool) -> VARIANT_BOOL {
    if value { VARIANT_TRUE } else { VARIANT_FALSE }
}

// ---------------------------------------------------------------------------
// the type library

/// The descriptions of the interfaces in the type library of the program.
struct TypeInfos {
    library: ITypeLib,
    omni_rig: ITypeInfo,
    rig: ITypeInfo,
    port_bits: ITypeInfo,
    /// the class `OmniRigX`, which names its events interface
    class: ITypeInfo,
}
// SAFETY: the type library objects of Windows may be called from any thread.
unsafe impl Send for TypeInfos {}
unsafe impl Sync for TypeInfos {}

/// The path of the program file, as Windows takes it.
fn exe_path() -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::env::current_exe().unwrap_or_default();
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn infos() -> Result<&'static TypeInfos> {
    static INFOS: OnceLock<Option<TypeInfos>> = OnceLock::new();
    let load = || unsafe {
        let library = LoadTypeLibEx(PCWSTR(exe_path().as_ptr()), REGKIND_NONE)?;
        Ok::<_, Error>(TypeInfos {
            omni_rig: library.GetTypeInfoOfGuid(&IOmniRigX::IID)?,
            rig: library.GetTypeInfoOfGuid(&IRigX::IID)?,
            port_bits: library.GetTypeInfoOfGuid(&IPortBits::IID)?,
            class: library.GetTypeInfoOfGuid(&CLSID_OMNIRIGX)?,
            library,
        })
    };
    INFOS.get_or_init(|| load().ok()).as_ref().ok_or_else(|| TYPE_E_CANTLOADLIBRARY.into())
}

/// `ComObj.pas, TAutoObject`: `IDispatch` from the description of the
/// interface, which calls the methods of the object by its virtual table.
macro_rules! dispatch {
    ($object:ident, $interface:ident, $info:ident) => {
        impl IDispatch_Impl for $object {
            fn GetTypeInfoCount(&self) -> Result<u32> {
                Ok(1)
            }

            fn GetTypeInfo(&self, index: u32, _locale: u32) -> Result<ITypeInfo> {
                if index == 0 { Ok(infos()?.$info.clone()) } else { Err(DISP_E_BADINDEX.into()) }
            }

            fn GetIDsOfNames(
                &self,
                _iid: *const GUID,
                names: *const PCWSTR,
                count: u32,
                _locale: u32,
                ids: *mut i32,
            ) -> Result<()> {
                unsafe { infos()?.$info.GetIDsOfNames(names, count, ids) }
            }

            fn Invoke(
                &self,
                id: i32,
                _iid: *const GUID,
                _locale: u32,
                flags: DISPATCH_FLAGS,
                parameters: *const DISPPARAMS,
                result: *mut VARIANT,
                exception: *mut EXCEPINFO,
                bad_argument: *mut u32,
            ) -> Result<()> {
                let this: $interface = self.to_interface();
                unsafe {
                    infos()?.$info.Invoke(
                        this.as_raw(),
                        id,
                        flags,
                        parameters.cast_mut(),
                        result,
                        exception,
                        bad_argument,
                    )
                }
            }
        }
    };
}

// ---------------------------------------------------------------------------
// OmniRigX

/// `AutoApp.pas, TOmniRigX`: what a client creates.
#[implement(IOmniRigX, IProvideClassInfo, IConnectionPointContainer)]
struct OmniRigX {
    client: Arc<Client>,
    rig1: IRigX,
    rig2: IRigX,
    _counted: Counted,
}

impl OmniRigX {
    /// `AutoApp.pas, TOmniRigX.Initialize`.
    fn new(shared: &Arc<Shared>) -> OmniRigX {
        let hub = &shared.com;
        let id = hub.last_id.fetch_add(1, Ordering::SeqCst) + 1;
        let client = Arc::new(Client { id, shared: shared.clone(), sink: Mutex::new(None) });
        let rig = |number| -> IRigX {
            let port_bits = PortBits { client: client.clone(), number, _counted: Counted::new(shared) }.into();
            RigX { client: client.clone(), number, port_bits, _counted: Counted::new(shared) }.into()
        };
        let object = OmniRigX { rig1: rig(1), rig2: rig(2), client: client.clone(), _counted: Counted::new(shared) };
        lock(&hub.clients).push(client);
        object
    }

    fn connection_point(&self, container: IConnectionPointContainer) -> IConnectionPoint {
        ConnectionPoint { client: self.client.clone(), container }.into()
    }
}

impl Drop for OmniRigX {
    /// `AutoApp.pas, TOmniRigX.Destroy`.
    fn drop(&mut self) {
        lock(&self.client.shared.com.clients).retain(|client| client.id != self.client.id);
        // the sink is released, which calls the client, without the lock
        let sink = lock(&self.client.sink).take();
        drop(sink);
    }
}

dispatch!(OmniRigX_Impl, IOmniRigX, omni_rig);

impl IOmniRigX_Impl for OmniRigX_Impl {
    unsafe fn InterfaceVersion(&self, value: *mut i32) -> HRESULT {
        unsafe { put(value, INTERFACE_VERSION) }
    }

    unsafe fn SoftwareVersion(&self, value: *mut i32) -> HRESULT {
        unsafe { put(value, SOFTWARE_VERSION) }
    }

    unsafe fn Rig1(&self, value: *mut *mut c_void) -> HRESULT {
        unsafe { put(value, self.rig1.clone().into_raw()) }
    }

    unsafe fn Rig2(&self, value: *mut *mut c_void) -> HRESULT {
        unsafe { put(value, self.rig2.clone().into_raw()) }
    }

    unsafe fn DialogVisible(&self, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { put(value, variant_bool(self.client.shared.visible())) }
    }

    unsafe fn SetDialogVisible(&self, value: VARIANT_BOOL) -> HRESULT {
        self.client.shared.request_visible(value.as_bool());
        S_OK
    }
}

impl IProvideClassInfo_Impl for OmniRigX_Impl {
    fn GetClassInfo(&self) -> Result<ITypeInfo> {
        Ok(infos()?.class.clone())
    }
}

impl IConnectionPointContainer_Impl for OmniRigX_Impl {
    fn EnumConnectionPoints(&self) -> Result<IEnumConnectionPoints> {
        let point = self.connection_point(self.to_interface());
        Ok(ConnectionPoints { point, taken: AtomicBool::new(false) }.into())
    }

    fn FindConnectionPoint(&self, iid: *const GUID) -> Result<IConnectionPoint> {
        // Windows passes identifiers from where they lie in its descriptions of calls, not aligned
        if !iid.is_null() && unsafe { iid.read_unaligned() } == DIID_IOMNIRIGX_EVENTS {
            Ok(self.connection_point(self.to_interface()))
        } else {
            Err(CONNECT_E_NOCONNECTION.into())
        }
    }
}

// ---------------------------------------------------------------------------
// the connection point of the events

/// `AxCtrls.pas, TConnectionPoint` of the kind `ckSingle`: an object sends
/// its events to one sink.
#[implement(IConnectionPoint)]
struct ConnectionPoint {
    client: Arc<Client>,
    container: IConnectionPointContainer,
}

impl IConnectionPoint_Impl for ConnectionPoint_Impl {
    fn GetConnectionInterface(&self) -> Result<GUID> {
        Ok(DIID_IOMNIRIGX_EVENTS)
    }

    fn GetConnectionPointContainer(&self) -> Result<IConnectionPointContainer> {
        Ok(self.container.clone())
    }

    fn Advise(&self, sink: Ref<'_, IUnknown>) -> Result<u32> {
        let sink = sink.ok()?;
        let mut connected = lock(&self.client.sink);
        if connected.is_some() {
            return Err(CONNECT_E_ADVISELIMIT.into());
        }
        // the sink as the events interface or, failing that, as the IDispatch that it is
        let mut events = null_mut();
        let dispatch = unsafe {
            if sink.query(&DIID_IOMNIRIGX_EVENTS, &mut events).is_ok() && !events.is_null() {
                IDispatch::from_raw(events)
            } else {
                sink.cast::<IDispatch>().map_err(|_| Error::from(CONNECT_E_CANNOTCONNECT))?
            }
        };
        *connected = Some(Sink(dispatch));
        Ok(COOKIE)
    }

    fn Unadvise(&self, cookie: u32) -> Result<()> {
        let mut connected = lock(&self.client.sink);
        if cookie != COOKIE || connected.is_none() {
            return Err(CONNECT_E_NOCONNECTION.into());
        }
        let sink = connected.take();
        // the sink is released, which calls the client, without the lock
        drop(connected);
        drop(sink);
        Ok(())
    }

    fn EnumConnections(&self) -> Result<IEnumConnections> {
        Err(E_NOTIMPL.into())
    }
}

/// The list of the connection points of an object: it has one.
#[implement(IEnumConnectionPoints)]
struct ConnectionPoints {
    point: IConnectionPoint,
    taken: AtomicBool,
}

impl IEnumConnectionPoints_Impl for ConnectionPoints_Impl {
    fn Next(&self, count: u32, points: *mut Option<IConnectionPoint>, fetched: *mut u32) -> HRESULT {
        if points.is_null() {
            return E_POINTER;
        }
        let given = u32::from(count > 0 && !self.taken.swap(true, Ordering::SeqCst));
        unsafe {
            if given == 1 {
                points.write(Some(self.point.clone()));
            }
            if !fetched.is_null() {
                fetched.write(given);
            }
        }
        if given == count { S_OK } else { S_FALSE }
    }

    fn Skip(&self, count: u32) -> Result<()> {
        let left = u32::from(!self.taken.swap(true, Ordering::SeqCst));
        if count <= left { Ok(()) } else { Err(Error::from(S_FALSE)) }
    }

    fn Reset(&self) -> Result<()> {
        self.taken.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumConnectionPoints> {
        let taken = AtomicBool::new(self.taken.load(Ordering::SeqCst));
        Ok(ConnectionPoints { point: self.point.clone(), taken }.into())
    }
}

// ---------------------------------------------------------------------------
// RigX

/// `AutoRig.pas, TRigX`: one of the two rigs, for one client.
#[implement(IRigX)]
struct RigX {
    client: Arc<Client>,
    number: usize,
    port_bits: IPortBits,
    _counted: Counted,
}

impl RigX_Impl {
    fn rig<T>(&self, action: impl FnOnce(&mut Rig) -> T) -> T {
        action(omni::lock(&self.client.shared.omni_rig).rig(self.number))
    }

    /// Reads a value of the rig for the client.
    unsafe fn get<T>(&self, to: *mut T, value: impl FnOnce(&mut Rig) -> T) -> HRESULT {
        if to.is_null() {
            return E_POINTER;
        }
        unsafe { put(to, self.rig(value)) }
    }

    fn set(&self, action: impl FnOnce(&mut Rig)) -> HRESULT {
        self.rig(action);
        S_OK
    }
}

dispatch!(RigX_Impl, IRigX, rig);

impl IRigX_Impl for RigX_Impl {
    unsafe fn RigType(&self, value: *mut BSTR) -> HRESULT {
        unsafe { self.get(value, |rig| BSTR::from(rig.rig_type())) }
    }

    unsafe fn ReadableParams(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.readable_params().to_int()) }
    }

    unsafe fn WriteableParams(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.writeable_params().to_int()) }
    }

    unsafe fn IsParamReadable(&self, param: i32, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| variant_bool(rig.readable_params().to_int() & param != 0)) }
    }

    unsafe fn IsParamWriteable(&self, param: i32, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| variant_bool(rig.writeable_params().to_int() & param != 0)) }
    }

    unsafe fn Status(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.status() as i32) }
    }

    unsafe fn StatusStr(&self, value: *mut BSTR) -> HRESULT {
        unsafe { self.get(value, |rig| BSTR::from(rig.status_str())) }
    }

    unsafe fn Freq(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.freq()) }
    }

    unsafe fn SetFreq(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_freq(value))
    }

    unsafe fn FreqA(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.freq_a()) }
    }

    unsafe fn SetFreqA(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_freq_a(value))
    }

    unsafe fn FreqB(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.freq_b()) }
    }

    unsafe fn SetFreqB(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_freq_b(value))
    }

    unsafe fn RitOffset(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.rit_offset()) }
    }

    unsafe fn SetRitOffset(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_rit_offset(value))
    }

    unsafe fn Pitch(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.pitch()) }
    }

    unsafe fn SetPitch(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_pitch(value))
    }

    unsafe fn Vfo(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.vfo().to_int()) }
    }

    unsafe fn SetVfo(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_vfo(RigParam::from_int(value)))
    }

    unsafe fn Split(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.split().to_int()) }
    }

    unsafe fn SetSplit(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_split_x(RigParam::from_int(value)))
    }

    unsafe fn Rit(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.rit().to_int()) }
    }

    unsafe fn SetRit(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_rit(RigParam::from_int(value)))
    }

    unsafe fn Xit(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.xit().to_int()) }
    }

    unsafe fn SetXit(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_xit(RigParam::from_int(value)))
    }

    unsafe fn Tx(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.tx().to_int()) }
    }

    unsafe fn SetTx(&self, value: i32) -> HRESULT {
        self.set(|rig| rig.set_tx(RigParam::from_int(value)))
    }

    unsafe fn Mode(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.mode().to_int()) }
    }

    /// `AutoRig.pas, TRigX.Set_Mode`.
    unsafe fn SetMode(&self, value: i32) -> HRESULT {
        let mut omni_rig = omni::lock(&self.client.shared.omni_rig);
        let set_both_modes = omni_rig.set_both_modes;
        omni_rig.rig(self.number).set_mode_x(RigParam::from_int(value), set_both_modes);
        S_OK
    }

    unsafe fn ClearRit(&self) -> HRESULT {
        self.set(|rig| rig.clear_rit())
    }

    unsafe fn SetSimplexMode(&self, freq: i32) -> HRESULT {
        self.set(|rig| rig.set_simplex_mode(freq))
    }

    unsafe fn SetSplitMode(&self, rx_freq: i32, tx_freq: i32) -> HRESULT {
        self.set(|rig| rig.set_split_mode(rx_freq, tx_freq))
    }

    unsafe fn FrequencyOfTone(&self, tone: i32, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.frequency_of_tone(tone)) }
    }

    /// `AutoRig.pas, TRigX.SendCustomCommand`. The values are the caller's:
    /// they are read and left as they are. A command that is not bytes is
    /// passed over, as in OmniRig, but with a line in the log; an end of the
    /// reply that is not bytes is no end.
    unsafe fn SendCustomCommand(&self, command: VARIANT, reply_length: i32, reply_end: VARIANT) -> HRESULT {
        // COM passes them by value, but the caller clears them; windows-rs
        // clears a VARIANT that goes out of scope, and what the caller then
        // frees again breaks the heap of Windows (wine lets it pass)
        let (command, reply_end) = (ManuallyDrop::new(command), ManuallyDrop::new(reply_end));
        let shared = &self.client.shared;
        let command = match unsafe { variant_bytes(&command) } {
            Ok(command) => command,
            Err(vt) => {
                shared.log(&format!("RIG{} {{!}}custom command passed over: a value of type {}", self.number, vt.0));
                return S_OK;
            }
        };
        let reply_end = match unsafe { variant_bytes(&reply_end) } {
            Ok(reply_end) => reply_end,
            Err(VT_EMPTY | VT_NULL | VT_ERROR) => Vec::new(),
            Err(vt) => {
                shared.log(&format!(
                    "RIG{} {{!}}custom command: the end of the reply is a value of type {}",
                    self.number, vt.0
                ));
                Vec::new()
            }
        };
        self.set(|rig| rig.send_custom_command(self.client.id, &command, reply_length, &reply_end))
    }

    unsafe fn GetRxFrequency(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.get_rx_frequency()) }
    }

    unsafe fn GetTxFrequency(&self, value: *mut i32) -> HRESULT {
        unsafe { self.get(value, |rig| rig.get_tx_frequency()) }
    }

    unsafe fn PortBits(&self, value: *mut *mut c_void) -> HRESULT {
        unsafe { put(value, self.port_bits.clone().into_raw()) }
    }
}

// ---------------------------------------------------------------------------
// PortBits

/// `AutoPort.pas, TPortBits`: the control lines of the port of a rig.
#[implement(IPortBits)]
struct PortBits {
    client: Arc<Client>,
    number: usize,
    _counted: Counted,
}

impl PortBits {
    /// Who has locked the lines of this rig.
    fn owner<'a>(&self, owners: &'a mut [Option<usize>; 2]) -> &'a mut Option<usize> {
        &mut owners[usize::from(self.number == 2)]
    }
}

impl Drop for PortBits {
    /// A client that lets go of the object without `Unlock` unlocks the
    /// lines, as when it ends.
    fn drop(&mut self) {
        let mut owners = lock(&self.client.shared.com.port_owners);
        let owner = self.owner(&mut owners);
        if *owner == Some(self.client.id) {
            *owner = None;
        }
    }
}

impl PortBits_Impl {
    unsafe fn get(&self, to: *mut VARIANT_BOOL, value: impl FnOnce(&mut Rig) -> bool) -> HRESULT {
        if to.is_null() {
            return E_POINTER;
        }
        let value = value(omni::lock(&self.client.shared.omni_rig).rig(self.number));
        unsafe { put(to, variant_bool(value)) }
    }

    /// Changes a line, unless another client has locked the lines.
    fn set(&self, action: impl FnOnce(&mut Rig)) -> HRESULT {
        let shared = &self.client.shared;
        let mut owners = lock(&shared.com.port_owners);
        if self.owner(&mut owners).is_some_and(|owner| owner != self.client.id) {
            shared.log(&format!("RIG{} {{!}}the port lines are locked by another client", self.number));
        } else {
            action(omni::lock(&shared.omni_rig).rig(self.number));
        }
        S_OK
    }
}

dispatch!(PortBits_Impl, IPortBits, port_bits);

impl IPortBits_Impl for PortBits_Impl {
    /// `AutoPort.pas, TPortBits.Lock` has an empty body: the lines are not
    /// locked, and a client gets the zero that Windows puts in the result
    /// before the call, False. Here the client locks the lines of the rig
    /// for itself and gets True, unless another client has locked them;
    /// until it unlocks them, or lets go of this object, the other clients
    /// cannot change them.
    unsafe fn Lock(&self, ok: *mut VARIANT_BOOL) -> HRESULT {
        let mut owners = lock(&self.client.shared.com.port_owners);
        let owner = self.owner(&mut owners);
        let free = owner.is_none_or(|owner| owner == self.client.id);
        if free {
            *owner = Some(self.client.id);
        }
        unsafe { put(ok, variant_bool(free)) }
    }

    unsafe fn Rts(&self, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| rig.rts_bit()) }
    }

    unsafe fn SetRts(&self, value: VARIANT_BOOL) -> HRESULT {
        self.set(|rig| rig.set_rts_bit(value.as_bool()))
    }

    unsafe fn Dtr(&self, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| rig.dtr_bit()) }
    }

    unsafe fn SetDtr(&self, value: VARIANT_BOOL) -> HRESULT {
        self.set(|rig| rig.set_dtr_bit(value.as_bool()))
    }

    unsafe fn Cts(&self, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| rig.cts_bit()) }
    }

    unsafe fn Dsr(&self, value: *mut VARIANT_BOOL) -> HRESULT {
        unsafe { self.get(value, |rig| rig.dsr_bit()) }
    }

    /// `AutoPort.pas, TPortBits.Unlock`, an empty body there.
    unsafe fn Unlock(&self) -> HRESULT {
        let mut owners = lock(&self.client.shared.com.port_owners);
        let owner = self.owner(&mut owners);
        if *owner == Some(self.client.id) {
            *owner = None;
        }
        S_OK
    }
}

// ---------------------------------------------------------------------------
// the class object and the thread of the server

/// What COM asks for a new `OmniRigX`.
#[implement(IClassFactory)]
struct Factory {
    shared: Arc<Shared>,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<'_, IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { object.write(null_mut()) };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = OmniRigX::new(&self.shared).into();
        unsafe { unknown.query(iid, object).ok() }
    }

    /// `ComObj.pas, TComObjectFactory.LockServer`: a lock counts as an object.
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            self.shared.com.object_created();
        } else {
            self.shared.com.object_released(&self.shared);
        }
        Ok(())
    }
}

/// The running COM server.
pub struct Server {
    stopped: Receiver<()>,
}

/// Starts the thread that registers the class `OmniRigX` with COM and then
/// sends the events to the clients.
pub fn start(shared: &Arc<Shared>) -> Server {
    let (events, receiver) = channel();
    *lock(&shared.com.events) = Some(events);
    let (stopping, stopped) = channel();
    let shared = shared.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let registration = serve(&shared);
            if let Err(error) = &registration {
                shared.log(&format!("{{!}}COM server: {error}"));
            }
            for event in receiver {
                fire(&shared.com, &event);
            }
            if let Ok(registration) = registration {
                let _ = CoRevokeClassObject(registration);
            }
            CoUninitialize();
        }
        let _ = stopping.send(());
    });
    Server { stopped }
}

impl Server {
    /// Takes the class away from COM. A client that does not answer an event
    /// is not waited for.
    pub fn stop(self, shared: &Shared) {
        *lock(&shared.com.events) = None;
        let _ = self.stopped.recv_timeout(Duration::from_secs(2));
    }
}

/// `ComServ.pas, TComServer.Initialize`: the registry is brought up to date
/// at every start, which may fail without harm, and the class is given to COM.
unsafe fn serve(shared: &Arc<Shared>) -> Result<u32> {
    let infos = infos()?;
    match registry::register(&infos.library) {
        Ok(scope) => shared.log(&format!("COM server registered {scope}")),
        Err(error) => shared.log(&format!("{{!}}COM server not registered: {error}")),
    }
    let factory: IClassFactory = Factory { shared: shared.clone() }.into();
    let registration =
        unsafe { CoRegisterClassObject(&CLSID_OMNIRIGX, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) }?;
    shared.log("COM server started");
    Ok(registration)
}

/// What the command line switches `/regserver` and `/unregserver` do.
pub fn register_command(register: bool) -> bool {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let done = if register {
            infos().and_then(|infos| registry::register(&infos.library)).is_ok()
        } else {
            registry::unregister();
            true
        };
        CoUninitialize();
        done
    }
}

/// `AutoApp.pas, ComNotifyVisible`, `ComNotifyRigType`, `DoComNotifyStatus`,
/// `DoComNotifyParams` and `DoComNotifyCustom`: calls the sinks of the
/// clients, the newest client first. The reply to a custom command goes to
/// the client that sent the command.
fn fire(hub: &Hub, event: &Event) {
    // IDispatch takes the arguments in reverse order
    let (id, mut arguments, only) = match event {
        Event::VisibleChange => (EVENT_VISIBLE_CHANGE, Vec::new(), None),
        Event::RigTypeChange(rig) => (EVENT_RIG_TYPE_CHANGE, vec![long(*rig)], None),
        Event::StatusChange(rig) => (EVENT_STATUS_CHANGE, vec![long(*rig)], None),
        Event::ParamsChange(rig, params) => (EVENT_PARAMS_CHANGE, vec![long(*params), long(*rig)], None),
        Event::CustomReply { rig_number, sender, command, reply } => {
            (EVENT_CUSTOM_REPLY, vec![byte_array(reply), byte_array(command), long(*rig_number)], Some(*sender))
        }
    };
    let sinks: Vec<Sink> = lock(&hub.clients)
        .iter()
        .rev()
        .filter(|client| only.is_none_or(|sender| client.id == sender))
        .filter_map(|client| lock(&client.sink).clone())
        .collect();
    let parameters = DISPPARAMS { rgvarg: arguments.as_mut_ptr(), cArgs: arguments.len() as u32, ..Default::default() };
    for sink in sinks {
        unsafe {
            // a client that has gone answers with an error, as it does to OmniRig
            let _ = sink.0.Invoke(id, &GUID::zeroed(), 0, DISPATCH_METHOD, &parameters, None, None, None);
        }
    }
    for argument in &mut arguments {
        unsafe {
            let _ = VariantClear(argument);
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{INVOKE_PROPERTYGET, INVOKE_PROPERTYPUT};
    use windows::Win32::System::Variant::{VT_DISPATCH, VT_I4};

    use super::*;
    use crate::app::{App, Options};

    /// The methods of an interface of the type library, in the order of its
    /// virtual table after the seven methods of `IDispatch`.
    fn methods(iid: &GUID) -> Vec<String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let dual = infos().unwrap().library.GetTypeInfoOfGuid(iid).unwrap();
            // the dispatch side of a dual interface leads to the side with the virtual table
            let table = dual.GetRefTypeInfo(dual.GetRefTypeOfImplType(u32::MAX).unwrap()).unwrap();
            let attributes = table.GetTypeAttr().unwrap();
            let count = (*attributes).cFuncs as usize;
            let mut methods = vec![String::new(); count];
            for index in 0..count {
                let function = table.GetFuncDesc(index as u32).unwrap();
                let mut name = BSTR::new();
                table.GetDocumentation((*function).memid, Some(&mut name), None, null_mut(), None).unwrap();
                let kind = match (*function).invkind {
                    INVOKE_PROPERTYGET => "get ",
                    INVOKE_PROPERTYPUT => "put ",
                    _ => "",
                };
                let slot = (*function).oVft as usize / size_of::<usize>() - 7;
                methods[slot] = format!("{kind}{name}/{}", (*function).cParams);
                table.ReleaseFuncDesc(function);
            }
            table.ReleaseTypeAttr(attributes);
            methods
        }
    }

    /// The traits of `interfaces.rs` are written in this order. A method
    /// that returns a value has it as its last parameter.
    #[test]
    fn the_interfaces_follow_the_type_library() {
        assert_eq!(
            methods(&IOmniRigX::IID),
            [
                "get InterfaceVersion/1",
                "get SoftwareVersion/1",
                "get Rig1/1",
                "get Rig2/1",
                "get DialogVisible/1",
                "put DialogVisible/1"
            ]
        );
        assert_eq!(
            methods(&IRigX::IID),
            [
                "get RigType/1",
                "get ReadableParams/1",
                "get WriteableParams/1",
                "IsParamReadable/2",
                "IsParamWriteable/2",
                "get Status/1",
                "get StatusStr/1",
                "get Freq/1",
                "put Freq/1",
                "get FreqA/1",
                "put FreqA/1",
                "get FreqB/1",
                "put FreqB/1",
                "get RitOffset/1",
                "put RitOffset/1",
                "get Pitch/1",
                "put Pitch/1",
                "get Vfo/1",
                "put Vfo/1",
                "get Split/1",
                "put Split/1",
                "get Rit/1",
                "put Rit/1",
                "get Xit/1",
                "put Xit/1",
                "get Tx/1",
                "put Tx/1",
                "get Mode/1",
                "put Mode/1",
                "ClearRit/0",
                "SetSimplexMode/1",
                "SetSplitMode/2",
                "FrequencyOfTone/2",
                "SendCustomCommand/3",
                "GetRxFrequency/1",
                "GetTxFrequency/1",
                "get PortBits/1",
            ]
        );
        assert_eq!(
            methods(&IPortBits::IID),
            ["Lock/1", "get Rts/1", "put Rts/1", "get Dtr/1", "put Dtr/1", "get Cts/1", "get Dsr/1", "Unlock/0"]
        );
    }

    #[test]
    fn the_versions() {
        assert_eq!(INTERFACE_VERSION, 0x0101);
        // 1.20, as the program file of OmniRig 1.20 says
        assert_eq!(SOFTWARE_VERSION, 0x0001_0014);
    }

    /// What a sink was called with: the number of the event and its
    /// arguments in the order of the type library.
    type Calls = Arc<Mutex<Vec<(i32, Vec<String>)>>>;

    #[implement(IDispatch)]
    struct TestSink(Calls);

    impl IDispatch_Impl for TestSink_Impl {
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
            flags: DISPATCH_FLAGS,
            parameters: *const DISPPARAMS,
            _result: *mut VARIANT,
            _exception: *mut EXCEPINFO,
            _bad_argument: *mut u32,
        ) -> Result<()> {
            assert_eq!(flags, DISPATCH_METHOD);
            let parameters = unsafe { &*parameters };
            let arguments = (0..parameters.cArgs as usize).rev().map(|index| unsafe {
                let argument = &*parameters.rgvarg.add(index);
                let content = &argument.Anonymous.Anonymous;
                match content.vt.0 {
                    0 => "empty".to_string(),
                    3 => content.Anonymous.lVal.to_string(),
                    _ => String::from_utf8(variant_bytes(argument).unwrap()).unwrap(),
                }
            });
            lock(&self.0).push((id, arguments.collect()));
            Ok(())
        }
    }

    fn app(name: &str, automation: bool) -> (App, std::sync::mpsc::Receiver<Command>) {
        let folder = std::env::temp_dir().join(format!("omnirig-{name}-{}", std::process::id()));
        App::start(Options { ini_path: folder.join("OmniRig.ini"), automation, sim_radio: true })
    }

    /// A server that cleared the values of `SendCustomCommand` would free
    /// what the caller frees again. An object in a VARIANT shows it by its
    /// count of references, without the help of the heap.
    #[test]
    fn a_custom_command_leaves_the_values_of_the_caller() {
        let (app, _commands) = app("custom", false);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let object: IOmniRigX = OmniRigX::new(&app.shared).into();
            let mut rig = null_mut();
            object.Rig1(&mut rig).ok().unwrap();
            let rig = IRigX::from_raw(rig);

            let counted: IDispatch = TestSink(Calls::default()).into();
            // the object outlives a server that lets it go once too often
            std::mem::forget(counted.clone());
            let references = || {
                let table = &counted.vtable().base__;
                (table.AddRef)(counted.as_raw());
                (table.Release)(counted.as_raw())
            };
            let mut command = VARIANT::default();
            (*command.Anonymous.Anonymous).vt = VT_DISPATCH;
            (*command.Anonymous.Anonymous).Anonymous.pdispVal = ManuallyDrop::new(Some(counted.clone()));
            let held = references();

            // the call takes the value as it is, as COM passes it
            rig.SendCustomCommand(std::ptr::read(&command), 0, VARIANT::default()).ok().unwrap();
            assert_eq!(references(), held);
            VariantClear(&mut command).unwrap();
            assert_eq!(references(), held - 1);
        }
    }

    #[test]
    fn a_client_and_its_events() {
        let (app, commands) = app("events", false);
        let hub = &app.shared.com;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let object: IOmniRigX = OmniRigX::new(&app.shared).into();
            // the object, its two rigs and their port bits
            assert_eq!(hub.objects.load(Ordering::SeqCst), 5);
            let id = lock(&hub.clients)[0].id;

            // by names, as a script calls
            let dispatch: IDispatch = object.cast().unwrap();
            let name: Vec<u16> = "rig2\0".encode_utf16().collect();
            let mut member = 0;
            dispatch.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut member).unwrap();
            assert_eq!(member, 4);
            let mut version = VARIANT::default();
            let nothing = DISPPARAMS::default();
            let get = windows::Win32::System::Com::DISPATCH_PROPERTYGET;
            dispatch.Invoke(1, &GUID::zeroed(), 0, get, &nothing, Some(&mut version), None, None).unwrap();
            assert_eq!((version.Anonymous.Anonymous.vt, version.Anonymous.Anonymous.Anonymous.lVal), (VT_I4, 0x0101));

            let container: IConnectionPointContainer = object.cast().unwrap();
            assert!(container.FindConnectionPoint(&IOmniRigX::IID).is_err());
            let mut points = [None];
            let mut fetched = 0;
            let list = container.EnumConnectionPoints().unwrap();
            assert_eq!(list.Next(&mut points, &mut fetched), S_OK);
            assert_eq!(points[0].take().unwrap().GetConnectionInterface().unwrap(), DIID_IOMNIRIGX_EVENTS);
            assert_eq!((list.Next(&mut points, &mut fetched), fetched), (S_FALSE, 0));

            let calls = Calls::default();
            let sink: IDispatch = TestSink(calls.clone()).into();
            let point = container.FindConnectionPoint(&DIID_IOMNIRIGX_EVENTS).unwrap();
            let cookie = point.Advise(&sink).unwrap();
            // an object has one sink
            assert_eq!(point.Advise(&sink).unwrap_err().code(), CONNECT_E_ADVISELIMIT);

            hub.rig_event(2, RigEvent::RigTypeChange);
            hub.rig_event(1, RigEvent::ParamsChange(0x804));
            for event in [
                Event::VisibleChange,
                Event::RigTypeChange(2),
                Event::StatusChange(2),
                Event::ParamsChange(1, 0x804),
                Event::CustomReply { rig_number: 1, sender: id, command: b"FA;".to_vec(), reply: Vec::new() },
                // the reply to the command of another client
                Event::CustomReply { rig_number: 1, sender: id + 1, command: b"FB;".to_vec(), reply: b"FB1;".to_vec() },
            ] {
                fire(hub, &event);
            }
            let text = |list: &[&str]| list.iter().map(|item| item.to_string()).collect::<Vec<_>>();
            assert_eq!(
                *lock(&calls),
                [
                    (1, text(&[])),
                    (2, text(&["2"])),
                    (3, text(&["2"])),
                    (4, text(&["1", "2052"])),
                    (5, text(&["1", "FA;", "empty"])),
                ]
            );

            assert_eq!(point.Unadvise(cookie + 1).unwrap_err().code(), CONNECT_E_NOCONNECTION);
            point.Unadvise(cookie).unwrap();
            assert_eq!(point.Unadvise(cookie).unwrap_err().code(), CONNECT_E_NOCONNECTION);
            fire(hub, &Event::VisibleChange);
            assert_eq!(lock(&calls).len(), 5);
            point.Advise(&sink).unwrap();

            // a client may keep a rig and let the object go: the rig works on
            let mut rig = null_mut();
            object.Rig1(&mut rig).ok().unwrap();
            let rig = IRigX::from_raw(rig);
            drop((dispatch, container, list, point, object));
            assert_eq!(hub.objects.load(Ordering::SeqCst), 2);
            assert!(lock(&hub.clients).is_empty());
            fire(hub, &Event::VisibleChange);
            assert_eq!(lock(&calls).len(), 5);
            let mut rig_type = BSTR::new();
            rig.RigType(&mut rig_type).ok().unwrap();
            assert_eq!(rig_type.to_string(), "NONE");
            drop(rig);
            assert_eq!(hub.objects.load(Ordering::SeqCst), 0);
        }
        // the program was not started by a client: it stays
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn a_program_that_a_client_started_ends_with_its_last_object() {
        let (app, commands) = app("automation", true);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let first: IOmniRigX = OmniRigX::new(&app.shared).into();
            let second: IOmniRigX = OmniRigX::new(&app.shared).into();
            let mut bits = null_mut();
            let mut rig = null_mut();
            second.Rig2(&mut rig).ok().unwrap();
            IRigX::from_raw(rig).PortBits(&mut bits).ok().unwrap();
            let bits = IPortBits::from_raw(bits);
            drop((first, second));
            // the port bits of a rig are still held
            assert!(commands.try_recv().is_err());
            let mut ok = VARIANT_FALSE;
            bits.Lock(&mut ok).ok().unwrap();
            assert_eq!(ok, VARIANT_TRUE);
            drop(bits);
        }
        assert_eq!(commands.try_recv(), Ok(Command::Exit));
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn a_client_locks_the_port_lines_of_a_rig() {
        let (app, _commands) = app("lock", false);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let bits = |object: &IOmniRigX| {
                let mut rig = null_mut();
                object.Rig1(&mut rig).ok().unwrap();
                let mut bits = null_mut();
                IRigX::from_raw(rig).PortBits(&mut bits).ok().unwrap();
                IPortBits::from_raw(bits)
            };
            let lock_lines = |bits: &IPortBits| {
                let mut ok = VARIANT_FALSE;
                bits.Lock(&mut ok).ok().unwrap();
                ok.as_bool()
            };
            let rts = |bits: &IPortBits| {
                let mut value = VARIANT_FALSE;
                bits.Rts(&mut value).ok().unwrap();
                value.as_bool()
            };
            let first: IOmniRigX = OmniRigX::new(&app.shared).into();
            let second: IOmniRigX = OmniRigX::new(&app.shared).into();
            let (mine, theirs) = (bits(&first), bits(&second));
            let before = rts(&mine);

            // OmniRig gives False and locks nothing
            assert!(lock_lines(&mine));
            assert!(lock_lines(&mine), "a second time");
            assert!(!lock_lines(&theirs));
            theirs.SetRts(variant_bool(!before)).ok().unwrap();
            assert_eq!(rts(&mine), before, "locked by the other client");
            mine.SetRts(variant_bool(!before)).ok().unwrap();
            assert_eq!(rts(&theirs), !before);

            mine.Unlock().ok().unwrap();
            assert!(lock_lines(&theirs));
            assert!(!lock_lines(&mine));
            // a client that lets go of its objects unlocks the lines
            drop((second, theirs));
            assert!(lock_lines(&mine));
        }
    }
}
