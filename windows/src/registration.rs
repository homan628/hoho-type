//! COM activation and the single Hong Kong TSF profile. Nothing here selects
//! the user's keyboard. Only the COM server lives under Software\Classes;
//! profiles and categories are managed through TSF.
use std::{
    ffi::{c_void, OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};

use windows::Win32::{
    Foundation::{
        CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, ERROR_ALREADY_EXISTS,
        ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, E_FAIL, E_POINTER, E_UNEXPECTED, HINSTANCE,
        HMODULE, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
    },
    System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IClassFactory, IClassFactory_Impl,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        LibraryLoader::GetModuleFileNameW,
        Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegGetValueW, RegSetValueExW, HKEY,
            HKEY_LOCAL_MACHINE, KEY_CREATE_SUB_KEY, KEY_SET_VALUE, REG_CREATED_NEW_KEY,
            REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
        },
        SystemServices::DLL_PROCESS_ATTACH,
    },
    UI::TextServices::{
        CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
        ITfInputProcessorProfileMgr, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIP_KEYBOARD,
    },
};
use windows_core::{
    implement, w, Error, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT, PCWSTR,
};

const CLSID: GUID = GUID::from_u128(0xb8209d32_18b9_44fb_9d8a_91f34baf0383);
const PROFILE: GUID = GUID::from_u128(0x9ba923cf_3bcd_4d38_9f03_678c2877fa89);
const LANGUAGE: u16 = 0x0c04;
const DESCRIPTION: &str = "HoHo Type";
const CATEGORIES: [GUID; 2] = [GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT];

static MODULE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);

/// Keep one in each independent COM object, including outstanding edit sessions.
pub(crate) struct ModuleLock(());

impl Default for ModuleLock {
    fn default() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for ModuleLock {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

#[no_mangle]
extern "system" fn DllMain(instance: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(instance.0, Ordering::Release);
    }
    BOOL(1)
}

pub(crate) fn module_handle() -> HINSTANCE {
    HINSTANCE(MODULE.load(Ordering::Acquire))
}

pub(crate) fn module_path() -> Result<PathBuf> {
    let module = module_handle();
    if module.0.is_null() {
        return Err(E_FAIL.into());
    }
    let mut buffer = vec![0u16; 32768];
    let count = unsafe { GetModuleFileNameW(Some(HMODULE(module.0)), &mut buffer) } as usize;
    if count == 0 || count == buffer.len() {
        return Err(Error::from_thread());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..count])))
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && SERVER_LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[implement(IClassFactory)]
struct Factory {
    _lock: ModuleLock,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        // COM guarantees valid, writable output storage when non-null.
        unsafe {
            clear_result(iid, out)?;
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            // QueryInterface adds a reference on success. The temporary
            // reference is released on *both* success and failure.
            crate::tsf::create_service()?.query(iid, out).ok()
        }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        SERVER_LOCKS
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                if lock.as_bool() {
                    n.checked_add(1)
                } else {
                    n.checked_sub(1)
                }
            })
            .map(|_| ())
            .map_err(|_| E_UNEXPECTED.into())
    }
}

unsafe fn clear_result(iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
    if out.is_null() {
        return Err(E_POINTER.into());
    }
    unsafe { out.write(null_mut()) };
    if iid.is_null() {
        return Err(E_POINTER.into());
    }
    Ok(())
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if let Err(error) = unsafe { clear_result(iid, out) } {
        return error.code();
    }
    if clsid.is_null() {
        return E_POINTER;
    }
    if unsafe { *clsid } != CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory {
        _lock: ModuleLock::default(),
    }
    .into();
    unsafe { factory.query(iid, out) }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn wide_z(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

fn class_key() -> Vec<u16> {
    wide_z(OsStr::new(&format!(
        r"Software\Classes\CLSID\{{{CLSID:?}}}"
    )))
}

impl Key {
    /// Refuse to take over the class of any previous installation.
    fn create(parent: HKEY, name: PCWSTR) -> Result<Self> {
        let mut key = HKEY::default();
        let mut created = Default::default();
        unsafe {
            RegCreateKeyExW(
                parent,
                name,
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_CREATE_SUB_KEY,
                None,
                &mut key,
                Some(&mut created),
            )
            .ok()?;
        }
        let key = Self(key);
        if created != REG_CREATED_NEW_KEY {
            return Err(ERROR_ALREADY_EXISTS.into());
        }
        Ok(key)
    }

    fn set_string(&self, name: PCWSTR, value: &OsStr) -> Result<()> {
        let data = wide_z(value);
        // REG_SZ counts bytes and includes the trailing UTF-16 NUL.
        unsafe {
            let bytes = std::slice::from_raw_parts(
                data.as_ptr().cast(),
                std::mem::size_of_val(data.as_slice()),
            );
            RegSetValueExW(self.0, name, None, REG_SZ, Some(bytes)).ok()
        }
    }
}

fn server_key() -> Vec<u16> {
    wide_z(OsStr::new(&format!(
        r"Software\Classes\CLSID\{{{CLSID:?}}}\InprocServer32"
    )))
}

fn delete_class() -> Result<()> {
    // Delete the two keys we created only, never a tree of unrelated keys.
    for key in [server_key(), class_key()] {
        let status = unsafe { RegDeleteKeyW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr())) };
        if status != ERROR_FILE_NOT_FOUND && status != ERROR_PATH_NOT_FOUND {
            status.ok()?;
        }
    }
    Ok(())
}

fn check_server_path() -> Result<()> {
    let key = server_key();
    let mut path = vec![0u16; 32768];
    let mut bytes = std::mem::size_of_val(path.as_slice()) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            None,
            RRF_RT_REG_SZ,
            None,
            Some(path.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()?;
    }
    let end = path.iter().position(|&u| u == 0).ok_or(E_FAIL)?;
    if !OsString::from_wide(&path[..end]).eq_ignore_ascii_case(module_path()?.as_os_str()) {
        return Err(E_FAIL.into());
    }
    Ok(())
}

fn register(profiles: &ITfInputProcessorProfileMgr, categories: &ITfCategoryMgr) -> Result<()> {
    let path = module_path()?;
    let name = class_key();
    let class = Key::create(HKEY_LOCAL_MACHINE, PCWSTR(name.as_ptr()))?;
    let mut added = 0;
    let result = (|| {
        class.set_string(PCWSTR::null(), OsStr::new(DESCRIPTION))?;
        let server = Key::create(class.0, w!("InprocServer32"))?;
        server.set_string(PCWSTR::null(), path.as_os_str())?;
        server.set_string(w!("ThreadingModel"), OsStr::new("Apartment"))?;
        for category in &CATEGORIES {
            unsafe {
                categories.RegisterCategory(&CLSID, category, &CLSID)?;
            }
            added += 1;
        }
        let title: Vec<_> = DESCRIPTION.encode_utf16().collect();
        let icon: Vec<_> = path.as_os_str().encode_wide().collect();
        unsafe {
            profiles.RegisterProfile(
                &CLSID,
                LANGUAGE,
                &PROFILE,
                &title,
                &icon,
                0,
                Default::default(),
                0,
                true,
                0,
            )
        }
    })();
    drop(class);
    if result.is_err() {
        for category in CATEGORIES[..added].iter().rev() {
            unsafe {
                let _ = categories.UnregisterCategory(&CLSID, category, &CLSID);
            }
        }
        let _ = delete_class();
    }
    result
}

fn unregister(profiles: &ITfInputProcessorProfileMgr, categories: &ITfCategoryMgr) -> Result<()> {
    check_server_path()?;
    unsafe {
        profiles.UnregisterProfile(&CLSID, LANGUAGE, &PROFILE, 0)?;
        for category in CATEGORIES.iter().rev() {
            categories.UnregisterCategory(&CLSID, category, &CLSID)?;
        }
    }
    delete_class()
}

fn with_tsf(f: fn(&ITfInputProcessorProfileMgr, &ITfCategoryMgr) -> Result<()>) -> HRESULT {
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialized.is_err() && initialized != RPC_E_CHANGED_MODE {
        return initialized;
    }
    let result = (|| unsafe {
        let profiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let categories = CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        f(&profiles, &categories)
    })();
    // All COM pointers above have gone out of scope. Only balance our own init.
    if initialized.is_ok() {
        unsafe { CoUninitialize() };
    }
    result.into()
}

#[no_mangle]
extern "system" fn DllRegisterServer() -> HRESULT {
    with_tsf(register)
}

#[no_mangle]
extern "system" fn DllUnregisterServer() -> HRESULT {
    with_tsf(unregister)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_key_and_activation_use_the_same_identifier() {
        let name = class_key();
        assert_eq!(
            String::from_utf16_lossy(&name[..name.len() - 1]).to_uppercase(),
            r"SOFTWARE\CLASSES\CLSID\{B8209D32-18B9-44FB-9D8A-91F34BAF0383}"
        );
        let mut raw = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { DllGetClassObject(&PROFILE, &IClassFactory::IID, &mut raw) },
            CLASS_E_CLASSNOTAVAILABLE
        );
        assert!(raw.is_null());
        assert_eq!(
            unsafe { DllGetClassObject(&CLSID, &IClassFactory::IID, &mut raw) },
            S_OK
        );
        let factory = unsafe { IClassFactory::from_raw(raw) };
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        unsafe {
            factory.LockServer(true).unwrap();
            factory.LockServer(false).unwrap();
            assert!(factory.LockServer(false).is_err());
        }
        drop(factory);
        assert_eq!(DllCanUnloadNow(), S_OK);
    }
}
