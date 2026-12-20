//! Menu of the taskbar button: new window, private window and frequent sites.
use crate::{
    i18n::t,
    store::{self, Favorite},
};
use std::cell::RefCell;
use windows::{
    Win32::{
        Storage::EnhancedStorage::PKEY_Title,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, StructuredStorage::PROPVARIANT,
        },
        UI::Shell::{
            Common::{IObjectArray, IObjectCollection},
            DestinationList, EnumerableObjectCollection, GetCurrentProcessExplicitAppUserModelID,
            ICustomDestinationList, IShellLinkW,
            PropertiesSystem::IPropertyStore,
            ShellLink,
        },
    },
    core::{HSTRING, Interface, Result},
};

struct Entry {
    title: String,
    arguments: String,
    /// File that holds the icon, the program itself by default.
    icon: Option<String>,
}

thread_local!(static SHOWN: RefCell<Option<Vec<String>>> = const { RefCell::new(None) });

/// Does nothing while the menu stays the same. Windows is called from another thread, because it can be slow.
pub fn update(sites: &[Favorite]) {
    let mut key: Vec<_> = sites.iter().map(|f| f.url.clone()).collect();
    let names = [t("new_window"), t("new_private_window"), t("show_frequent")];
    key.extend(names.iter().cloned());
    if SHOWN.with_borrow(|s| s.as_ref() == Some(&key)) {
        return;
    }
    SHOWN.set(Some(key));
    let sites: Vec<_> = sites
        .iter()
        .map(|f| Entry {
            title: f.title.clone(),
            arguments: format!("{}\"{}\"", profile(), f.url.replace('"', "%22")),
            icon: icon_file(&f.url),
        })
        .collect();
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
            let _ = build(names, sites);
            CoUninitialize();
        }
    });
}
/// The menu must open the profile in use, when it is not the usual one.
fn profile() -> String {
    let custom = std::env::args().any(|a| a == "--profile");
    if custom { format!("--profile \"{}\" ", store::profile_dir().display()) } else { String::new() }
}
/// Windows needs an `.ico` file, which can simply wrap a PNG image.
fn icon_file(url: &str) -> Option<String> {
    let png = std::fs::read(store::icon_path(url)).ok()?;
    let side = |at: usize| png.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let (w, h) = (side(16)?, side(20)?);
    let byte = |n: u32| if n > 255 { 0 } else { n as u8 };
    let mut ico = vec![0, 0, 1, 0, 1, 0, byte(w), byte(h), 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    let path = store::icon_path(url).with_extension("ico");
    std::fs::write(&path, ico).ok()?;
    Some(path.to_string_lossy().into_owned())
}
unsafe fn build([window, private, frequent]: [String; 3], sites: Vec<Entry>) -> Result<()> {
    unsafe {
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(id) = GetCurrentProcessExplicitAppUserModelID() {
            let _ = list.SetAppID(id);
            CoTaskMemFree(Some(id.0 as _));
        }
        let mut room = 0;
        // Windows refuses the whole category if it holds an entry that the user removed from the menu.
        let removed: IObjectArray = list.BeginList(&mut room)?;
        let removed: Vec<String> = (0..removed.GetCount()?)
            .filter_map(|i| {
                let mut b = [0u16; 2048];
                removed.GetAt::<IShellLinkW>(i).ok()?.GetArguments(&mut b).ok()?;
                Some(String::from_utf16_lossy(&b).trim_end_matches('\0').to_string())
            })
            .collect();
        let sites = collection(sites.iter().filter(|e| !removed.contains(&e.arguments)).take(room as usize))?;
        if sites.GetCount()? > 0 {
            // Fails when the user turned off recent items in Windows.
            let _ = list.AppendCategory(&HSTRING::from(frequent), &sites);
        }
        let task = |title, option| Entry { title, arguments: format!("{}{option}", profile()), icon: None };
        let tasks = [task(window, "--new-window"), task(private, "--private-window")];
        list.AddUserTasks(&collection(tasks.iter())?)?;
        list.CommitList()
    }
}
unsafe fn collection<'a>(entries: impl Iterator<Item = &'a Entry>) -> Result<IObjectCollection> {
    unsafe {
        let exe = HSTRING::from(std::env::current_exe().unwrap_or_default().as_os_str());
        let v: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for e in entries {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&exe)?;
            link.SetArguments(&HSTRING::from(&e.arguments))?;
            link.SetIconLocation(&e.icon.as_ref().map_or(exe.clone(), HSTRING::from), 0)?;
            let properties: IPropertyStore = link.cast()?;
            properties.SetValue(&PKEY_Title, &PROPVARIANT::from(e.title.as_str()))?;
            properties.Commit()?;
            v.AddObject(&link)?;
        }
        Ok(v)
    }
}
