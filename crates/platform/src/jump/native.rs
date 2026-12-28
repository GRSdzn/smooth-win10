//! Read-only shell bindings. Custom and pinned categories are not exposed
//! by IApplicationDocumentLists. Only the isolated reader calls the Win10
//! interfaces below. If unavailable, the documented document lists still work.
use crate::util::{take, text};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows::core::*;
use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Title};
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemServices::SFGAO_FOLDER;
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Section {
    Pinned,
    Named(String),
    Recent,
    Frequent,
    Tasks,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Raw {
    pub section: Section,
    pub title: String,
    pub path: String,
    pub args: Option<String>,
    pub folder: bool,
}

// ABI of the Windows 10 destination-list reader, build 10547 and up.
// Querying a specific IID is essential. The older vtables differ.
#[repr(C)]
#[derive(Default)]
struct Category {
    kind: u32,
    value: usize,
    count: u32,
    reserved: [usize; 12],
}

#[interface("507101cd-f6ad-46c8-8e20-eeb9e6bac47f")]
unsafe trait Categories: IUnknown {
    fn unused_minimum(&self) -> HRESULT;
    fn select_app(&self, id: PCWSTR) -> HRESULT;
    fn unused_slots(&self) -> HRESULT;
    fn count(&self, result: *mut u32) -> HRESULT;
    fn category(&self, index: u32, flags: i32, out: *mut Category) -> HRESULT;
    fn unused_delete(&self) -> HRESULT;
    fn entries(&self, index: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
}

#[interface("e9c5ef8d-fd41-4f72-ba87-eb03bad5817c")]
unsafe trait Automatic: IUnknown {
    fn select_app(&self, id: PCWSTR, link: PCWSTR, other: PCWSTR) -> HRESULT;
    fn unused_has_list(&self) -> HRESULT;
    fn list(&self, kind: i32, limit: u32, flags: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
}

const AUTOMATIC: GUID = GUID::from_u128(0xf0ae1542_f497_484b_a175_a20db09144ba);
const PER_SECTION: u32 = 16;

unsafe fn collection(f: impl FnOnce(*const GUID, *mut *mut c_void) -> HRESULT) -> Option<IObjectArray> {
    let mut p = null_mut();
    f(&IObjectCollection::IID, &mut p).ok().ok()?;
    if p.is_null() {
        return None;
    }
    IObjectCollection::from_raw(p).cast().ok()
}

unsafe fn read_item(object: &IUnknown, section: Section) -> Option<Raw> {
    if let Ok(link) = object.cast::<IShellLinkW>() {
        let props = link.cast::<IPropertyStore>().ok()?;
        let mut title = props.GetValue(&PKEY_Title).ok().map(|v| v.to_string()).unwrap_or_default();
        if title.trim().is_empty() {
            let mut description = [0u16; 512];
            if link.GetDescription(&mut description).is_ok() {
                title = text(&description);
            }
        }
        let mut path = vec![0u16; 32768];
        link.GetPath(&mut path, null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let path = text(&path);
        if path.is_empty() {
            return None;
        }
        let mut args = props.GetValue(&PKEY_Link_Arguments).ok().map(|v| v.to_string()).unwrap_or_default();
        if args.is_empty() {
            let mut buf = vec![0u16; 32768];
            link.GetArguments(&mut buf).ok()?;
            args = text(&buf);
        }
        return Some(Raw { section, title, path, args: Some(args), folder: false });
    }
    let item = object.cast::<IShellItem>().ok()?;
    let path = take(item.GetDisplayName(SIGDN_FILESYSPATH).or_else(|_| item.GetDisplayName(SIGDN_URL)).ok()?);
    let folder = item.GetAttributes(SFGAO_FOLDER).is_ok_and(|flags| flags.contains(SFGAO_FOLDER));
    let title = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take).unwrap_or_default();
    Some(Raw { section, title, path, args: None, folder })
}

unsafe fn append(out: &mut Vec<Raw>, section: Section, list: Option<IObjectArray>) {
    let Some(list) = list else { return };
    for i in 0..list.GetCount().unwrap_or(0).min(PER_SECTION) {
        if let Some(item) = list.GetAt::<IUnknown>(i).ok().and_then(|o| read_item(&o, section.clone())) {
            out.push(item);
        }
    }
}

unsafe fn documents(id: &HSTRING, kind: APPDOCLISTTYPE) -> Option<IObjectArray> {
    let docs: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER).ok()?;
    docs.SetAppID(id).ok()?;
    docs.GetList(kind, PER_SECTION).ok()
}

unsafe fn pinned(id: PCWSTR) -> Option<IObjectArray> {
    let a: Automatic = CoCreateInstance(&AUTOMATIC, None, CLSCTX_INPROC_SERVER).ok()?;
    a.select_app(id, PCWSTR(null()), PCWSTR(null())).ok().ok()?;
    collection(|iid, out| a.list(0, PER_SECTION, 1, iid, out))
}

pub(super) fn read(id: &str, history: bool) -> Vec<Raw> {
    let mut out = vec![];
    let id = HSTRING::from(id);
    let key = PCWSTR(id.as_ptr());
    unsafe {
        if history {
            append(&mut out, Section::Pinned, pinned(key));
        }
        let mut standard = false;
        if let Ok(categories) = CoCreateInstance::<_, Categories>(&DestinationList, None, CLSCTX_INPROC_SERVER) {
            let mut count = 0;
            if categories.select_app(key).is_ok() && categories.count(&mut count).is_ok() {
                for i in 0..count.min(12) {
                    let mut cat = Category::default();
                    if categories.category(i, 1, &mut cat).is_err() {
                        continue;
                    }
                    match cat.kind {
                        0 => {
                            let name = take(PWSTR(cat.value as *mut u16));
                            if history {
                                append(&mut out, Section::Named(name), collection(|iid, p| categories.entries(i, iid, p)));
                            }
                        }
                        1 if history => {
                            standard = true;
                            if cat.value as u32 == 1 {
                                append(&mut out, Section::Frequent, documents(&id, ADLT_FREQUENT));
                            } else {
                                append(&mut out, Section::Recent, documents(&id, ADLT_RECENT));
                            }
                        }
                        2 => append(&mut out, Section::Tasks, collection(|iid, p| categories.entries(i, iid, p))),
                        _ => {}
                    }
                }
            }
        }
        if history && !standard && !out.iter().any(|e| matches!(e.section, Section::Named(_))) {
            append(&mut out, Section::Recent, documents(&id, ADLT_RECENT));
        }
    }
    out.sort_by_key(|r| matches!(r.section, Section::Tasks));
    out
}
