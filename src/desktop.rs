//! The place of Lys in Windows: its entry in the Start menu, its pin in the taskbar, and the default browser.
use crate::{
    place::{self, ID, KIND},
    sharing, store, window,
};
use std::path::{Path, PathBuf};
use windows::{
    Foundation::Uri,
    Storage::Streams::DataReader,
    UI::Shell::TaskbarManager,
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior},
        HttpClient,
    },
    Win32::{
        Globalization::{DATE_LONGDATE, GetDateFormatEx, GetUserDefaultLocaleName},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            Registry::HKEY_CURRENT_USER,
            SystemInformation::GetLocalTime,
            Threading::GetCurrentProcessId,
        },
        UI::{
            Shell::{
                AL_EFFECTIVE, AT_URLPROTOCOL, ApplicationAssociationRegistration, AssocIsDangerous,
                IApplicationAssociationRegistration, IShellItem, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
                SHCreateItemFromParsingName, SetCurrentProcessExplicitAppUserModelID,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        },
    },
    core::{HSTRING, PCWSTR, Result},
};

/// Where the programs of this user keep their data.
pub fn data_folder() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into()))
}
/// Full Windows locale, such as `fr-FR`.
pub fn system_locale() -> String {
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut b) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}
/// The date of today, written in full in a language such as `fr` or `pt-BR`.
pub fn long_date(language: &str) -> String {
    let mut text = [0u16; 120];
    let name = HSTRING::from(language);
    let n = unsafe { GetDateFormatEx(&name, DATE_LONGDATE, None, PCWSTR::null(), Some(&mut text), None) };
    String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
}
/// Year, month, day, hour, minute and second.
pub fn local_time() -> [u16; 6] {
    let t = unsafe { GetLocalTime() };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond]
}
/// Whether Windows says that files of this type, in lower case without a dot, could run something.
pub fn is_dangerous(kind: &str) -> bool {
    unsafe { AssocIsDangerous(&HSTRING::from(format!(".{kind}"))) }.as_bool()
}

/// Downloads a file. Filter lists and extensions use this: `URLDownloadToFile` fails on some copies of Windows.
pub fn download(url: &str) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let sent = || -> Result<(i32, Vec<u8>)> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        filter.CacheControl()?.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        filter.CacheControl()?.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        let r = client.GetAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;
        let buffer = r.Content()?.ReadAsBufferAsync()?.join()?;
        let mut bytes = vec![0; buffer.Length()? as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
        Ok((r.StatusCode()?.0, bytes))
    };
    match sent() {
        Ok((200, bytes)) => Some(bytes),
        _ => None,
    }
}

fn entry() -> Option<PathBuf> {
    Some(sharing::programs()?.join("Lys.lnk"))
}
/// Windows only pins a program that the Start menu lists under the name its process goes by.
pub fn claim_name(first_run: bool) {
    let Some(file) = entry() else { return };
    if first_run {
        let exe = std::env::current_exe().unwrap_or_default();
        let _ = place::write_link(&file, &exe, "", &exe, ID);
    }
    // Without the entry, the name would part the windows from a pin that the user made.
    if file.is_file() {
        let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(ID)) };
    }
}
/// Calls `ready` once Windows can ask the user about the pin: it must know the entry, and Lys must be in front.
pub fn when_ready_to_pin(ready: impl FnOnce() + Send + 'static) {
    if window::is_test("pin", ID) {
        return;
    }
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let name = HSTRING::from(format!("shell:AppsFolder\\{}", ID));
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
    if place::register(HKEY_CURRENT_USER, &exe).is_ok() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
    window::open_outside("ms-settings:defaultapps?registeredAppUser=Lys");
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
        HKEY, KEY_ALL_ACCESS, REG_PROCESS_APPKEY, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegLoadAppKeyW,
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
        place::register(root, Path::new("C:\\My apps\\Lys.exe")).unwrap();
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
