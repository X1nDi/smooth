//! Only the current state changes. The schedule and colour temperature live in a separate key.
use smooth_core::night_light::{parse, State};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::*;

// The system's Night light quick action. This interface is private to Windows.
// Load only the system DLL and require the expected interface before calling it.
#[interface("40C037CC-D8BF-489E-8697-D66BAA3221BF")]
unsafe trait ISettingItem: IUnknown {
    // IInspectable
    fn iids(&self, count: *mut u32, values: *mut *mut GUID) -> HRESULT;
    fn class_name(&self, out: *mut HSTRING) -> HRESULT;
    fn trust_level(&self, out: *mut i32) -> HRESULT;
    fn id(&self, out: *mut HSTRING) -> HRESULT;
    fn kind(&self, out: *mut i32) -> HRESULT;
    fn policy(&self, out: *mut i32) -> HRESULT;
    fn enabled(&self, out: *mut i32) -> HRESULT;
    fn applicable(&self, out: *mut i32) -> HRESULT;
    fn description(&self, out: *mut HSTRING) -> HRESULT;
    fn updating(&self, out: *mut i32) -> HRESULT;
    fn get(&self, key: Ref<'_, HSTRING>, out: *mut Option<IInspectable>) -> HRESULT;
    fn set(&self, key: Ref<'_, HSTRING>, value: Ref<'_, IInspectable>) -> HRESULT;
}

type GetSetting = unsafe extern "system" fn(Ref<'_, HSTRING>, *mut Option<IInspectable>, u32) -> HRESULT;
fn item() -> Result<ISettingItem> {
    static GET: OnceLock<Option<GetSetting>> = OnceLock::new();
    let get = GET
        .get_or_init(|| unsafe {
            let dll = LoadLibraryExW(w!("SettingsHandlers_Display.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let proc = GetProcAddress(dll, s!("GetSetting"))?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetSetting>(proc))
        })
        .ok_or_else(Error::empty)?;
    // Ref passes the HSTRING handle by value, as required by the WinRT ABI.
    let mut object = None;
    unsafe { get(h!("SystemSettings_Display_BlueLight_ManualToggleQuickAction").into(), &mut object, 0).ok()? };
    object.ok_or_else(Error::empty)?.cast()
}

fn value(setting: &ISettingItem) -> Result<bool> {
    let mut v = None;
    unsafe { setting.get(h!("Value").into(), &mut v).ok()? };
    v.ok_or_else(Error::empty)?.cast::<IPropertyValue>()?.GetBoolean()
}

fn request(setting: &ISettingItem, target: bool) -> Result<()> {
    let v = PropertyValue::CreateBoolean(target)?;
    unsafe { setting.set(h!("Value").into(), (&v).into()).ok() }
}

fn ready(s: &ISettingItem) -> bool {
    let (mut enabled, mut applicable, mut policy) = (0, 0, 0);
    unsafe { s.enabled(&mut enabled).is_ok() && s.applicable(&mut applicable).is_ok() && s.policy(&mut policy).is_ok() && enabled != 0 && applicable != 0 && policy == 0 }
}

/// Keep the action on the UI apartment until the shell closes. Its initial
/// boolean is a placeholder until Windows finishes loading the setting.
pub struct QuickAction(Option<ISettingItem>);

impl QuickAction {
    pub fn open() -> Self {
        let action = item().ok();
        if let Some(s) = &action {
            let _ = value(s);
        }
        Self(action)
    }

    pub fn active(&self) -> Option<bool> {
        match &self.0 {
            Some(s) if ready(s) => value(s).ok(),
            Some(_) => None,
            None => active(),
        }
    }

    pub fn set_active(&self, target: bool) -> Option<()> {
        match &self.0 {
            Some(s) if ready(s) => request(s, target).ok(),
            Some(_) => None,
            None => set_active(target),
        }
    }
}

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";

fn read() -> Option<State> {
    let mut data = [0u8; 64];
    let mut len = data.len() as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(KEY), &HSTRING::from("Data"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?;
    }
    parse(&data[..len as usize])
}

pub fn active() -> Option<bool> {
    Some(read()?.active)
}

pub fn toggle() -> Option<bool> {
    let state = read()?;
    let target = !state.active;
    write(state)?;
    active().filter(|on| *on == target)
}

/// Request an explicit state without treating the registry write as confirmation.
pub fn set_active(target: bool) -> Option<()> {
    let state = read()?;
    if state.active != target {
        write(state)?;
    }
    Some(())
}

fn write(state: State) -> Option<()> {
    static LAST_WRITE: Mutex<u64> = Mutex::new(0);
    let mut last = LAST_WRITE.lock().ok()?;
    let (data, stamp) = state.toggled_after(SystemTime::now().duration_since(UNIX_EPOCH).ok()?, *last);
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(KEY), &HSTRING::from("Data"), REG_BINARY.0, Some(data.as_ptr().cast()), data.len() as u32).ok().ok()?;
    }
    *last = stamp;
    Some(())
}
