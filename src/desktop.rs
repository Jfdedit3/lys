//! The place of Lys in Windows: its entry in the Start menu, its pin in the taskbar, and the default browser.
use crate::{notifications, sharing, store, window};
use std::path::{Path, PathBuf};
use windows::{
    UI::Shell::TaskbarManager,
    Win32::{
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            Registry::{HKEY, HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
            Threading::GetCurrentProcessId,
        },
        UI::{
            Shell::{
                AL_EFFECTIVE, AT_URLPROTOCOL, ApplicationAssociationRegistration, IApplicationAssociationRegistration,
                IShellItem, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHCreateItemFromParsingName,
                SetCurrentProcessExplicitAppUserModelID,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        },
    },
    core::{HSTRING, PCWSTR, Result},
};

/// Name of the links and files of Lys in the registry.
const KIND: &str = "LysHTML";
const CLIENT: &str = "Software\\Clients\\StartMenuInternet\\Lys";
const FILES: [&str; 3] = [".htm", ".html", ".pdf"];

fn entry() -> Option<PathBuf> {
    Some(sharing::programs()?.join("Lys.lnk"))
}
/// Windows only pins a program that the Start menu lists under the name its process goes by.
pub fn claim_name(first_run: bool) {
    let Some(file) = entry() else { return };
    if first_run {
        let exe = std::env::current_exe().unwrap_or_default();
        let _ = sharing::write_link(&file, &exe, "", &exe, notifications::ID);
    }
    // Without the entry, the name would part the windows from a pin that the user made.
    if file.is_file() {
        let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(notifications::ID)) };
    }
}
/// Calls `ready` once Windows can ask the user about the pin: it must know the entry, and Lys must be in front.
pub fn when_ready_to_pin(ready: impl FnOnce() + Send + 'static) {
    if window::is_test("pin", notifications::ID) {
        return;
    }
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let name = HSTRING::from(format!("shell:AppsFolder\\{}", notifications::ID));
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let mut process = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
            let known = || SHCreateItemFromParsingName::<_, _, IShellItem>(&name, None).is_ok();
            if process == GetCurrentProcessId() && known() {
                return ready();
            }
        }
    });
}
/// Windows shows its own question, then pins Lys if the user agrees. Older versions refuse without a word.
pub fn ask_to_pin() -> Result<()> {
    let bar = TaskbarManager::GetDefault()?;
    if bar.IsSupported()? && bar.IsPinningAllowed()? {
        bar.RequestPinCurrentAppAsync()?;
    }
    Ok(())
}

/// Whether Windows opens web links with Lys.
pub fn is_default_browser() -> bool {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("LYS_TEST_DEFAULT") {
        return Path::new(&file).exists();
    }
    let ask = |kind: &str| unsafe {
        let known: IApplicationAssociationRegistration = windows::Win32::System::Com::CoCreateInstance(
            &ApplicationAssociationRegistration,
            None,
            windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
        )?;
        let name = known.QueryCurrentDefault(&HSTRING::from(kind), AT_URLPROTOCOL, AL_EFFECTIVE)?;
        Result::Ok(crate::engine::take_string(name))
    };
    ["http", "https"].iter().all(|kind| ask(kind).is_ok_and(|name| name == KIND))
}
/// Programs cannot make themselves the default browser: Lys joins the list, and the user picks it there.
pub fn choose_default_browser() {
    if window::is_test("default-browser", "") {
        return;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    if register(HKEY_CURRENT_USER, &exe).is_ok() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
    window::open_outside("ms-settings:defaultapps?registeredAppUser=Lys");
}
fn register(root: HKEY, exe: &Path) -> Result<()> {
    let exe = exe.display();
    // What follows the dashes is never read as an option.
    let (icon, open) = (format!("{exe},0"), format!("\"{exe}\" -- \"%1\""));
    let (kind, abilities) = (format!("Software\\Classes\\{KIND}"), format!("{CLIENT}\\Capabilities"));
    let set = |key: &str, name: &str, value: &str| unsafe {
        let value = HSTRING::from(value);
        let size = (value.len() as u32 + 1) * 2;
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let name = if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
        RegSetKeyValueW(root, &key, name, REG_SZ.0, Some(value.as_ptr().cast()), size).ok()
    };
    set(&kind, "", "Lys Document")?;
    set(&format!("{kind}\\Application"), "ApplicationName", window::APP_NAME)?;
    set(&format!("{kind}\\Application"), "ApplicationIcon", &icon)?;
    set(&format!("{kind}\\DefaultIcon"), "", &icon)?;
    set(&format!("{kind}\\shell\\open\\command"), "", &open)?;
    set(CLIENT, "", window::APP_NAME)?;
    set(&format!("{CLIENT}\\DefaultIcon"), "", &icon)?;
    set(&format!("{CLIENT}\\shell\\open\\command"), "", &format!("\"{exe}\""))?;
    set(&abilities, "ApplicationName", window::APP_NAME)?;
    set(&abilities, "ApplicationDescription", "Lys web browser")?;
    set(&abilities, "ApplicationIcon", &icon)?;
    set(&format!("{abilities}\\StartMenu"), "StartMenuInternet", window::APP_NAME)?;
    for link in ["http", "https"] {
        set(&format!("{abilities}\\URLAssociations"), link, KIND)?;
    }
    for file in FILES {
        set(&format!("{abilities}\\FileAssociations"), file, KIND)?;
        set(&format!("Software\\Classes\\{file}\\OpenWithProgids"), KIND, "")?;
    }
    set("Software\\RegisteredApplications", window::APP_NAME, &abilities)
}

/// Windows gives the path of a file, where Lys needs an address.
pub fn address_of(argument: &str) -> String {
    let path = Path::new(argument);
    if argument.contains("://") || !path.is_absolute() || !path.is_file() {
        return argument.into();
    }
    let parts: Vec<_> = argument.split(['\\', '/']).map(|part| store::encode(part).replace("%3A", ":")).collect();
    let start = if argument.starts_with("\\\\") { "file:" } else { "file:///" };
    format!("{start}{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{
        KEY_ALL_ACCESS, REG_PROCESS_APPKEY, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegLoadAppKeyW,
    };

    #[test]
    fn opens_files_by_their_address() {
        let file = std::env::temp_dir().join(format!("lys {} é.html", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let url = address_of(&file.to_string_lossy());
        assert!(url.starts_with("file:///") && url.ends_with("%20%C3%A9.html"), "{url}");
        assert_eq!(store::parse_address(&url), Some(url.clone()));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(address_of("https://example.com/a b"), "https://example.com/a b");
        assert_eq!(address_of("example.com"), "example.com");
    }
    /// The keys go to a file of their own, not to the registry of the user.
    #[test]
    fn registers_as_a_browser() {
        let file = std::env::temp_dir().join(format!("lys-keys-{}", std::process::id()));
        let path = HSTRING::from(file.as_os_str());
        let mut root = HKEY::default();
        unsafe { RegLoadAppKeyW(&path, &mut root, KEY_ALL_ACCESS.0, REG_PROCESS_APPKEY, None) }.ok().unwrap();
        register(root, Path::new("C:\\My apps\\Lys.exe")).unwrap();
        let read = |key: &str, name: &str| {
            let (mut text, mut size) = ([0u16; 256], 512);
            let (key, name) = (HSTRING::from(key), HSTRING::from(name));
            let data = Some(text.as_mut_ptr().cast());
            unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, data, Some(&mut size)) }.ok().unwrap();
            String::from_utf16_lossy(&text[..size as usize / 2 - 1])
        };
        let abilities = read("Software\\RegisteredApplications", "Lys");
        assert_eq!(read(&format!("{abilities}\\URLAssociations"), "https"), KIND);
        assert_eq!(read(&format!("{abilities}\\FileAssociations"), ".html"), KIND);
        let open = read(&format!("Software\\Classes\\{KIND}\\shell\\open\\command"), "");
        assert_eq!(open, "\"C:\\My apps\\Lys.exe\" -- \"%1\"");
        let _ = unsafe { RegCloseKey(root) };
        for end in ["", ".LOG1", ".LOG2"] {
            let _ = std::fs::remove_file(format!("{}{end}", file.display()));
        }
    }
}
