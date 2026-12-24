use crate::{extensions, store};
use std::{sync::mpsc, time::Instant};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::HWND, System::Com::*, UI::WindowsAndMessaging::*},
    core::{HSTRING, Interface, PWSTR, w},
};
#[test]
fn probe() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = std::fs::remove_dir_all(store::profile_dir().join("extensions"));
        let mut v = PWSTR::null();
        GetAvailableCoreWebView2BrowserVersionString(None, &mut v).unwrap();
        let version = v.to_string().unwrap();
        println!("WebView2 {version}");
        let o: ICoreWebView2EnvironmentOptions = CoreWebView2EnvironmentOptions::default().into();
        o.cast::<ICoreWebView2EnvironmentOptions6>().unwrap().SetAreBrowserExtensionsEnabled(true).unwrap();
        let (tx, rx) = mpsc::channel();
        let dir = HSTRING::from(std::env::temp_dir().join(format!("wv-{}", std::process::id())).as_os_str());
        CreateCoreWebView2EnvironmentWithOptions(None, &dir, &o,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, e| { println!("env {r:?}"); let _ = tx.send(e.unwrap()); Ok(()) }))).unwrap();
        let env = wait_with_pump(rx).unwrap();
        let h: HWND = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_OVERLAPPEDWINDOW, 0, 0, 500, 500, None, None, None, None).unwrap();
        let (tx, rx) = mpsc::channel();
        env.CreateCoreWebView2Controller(h, &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| { println!("controller {r:?}"); let _ = tx.send(c.unwrap()); Ok(()) }))).unwrap();
        let controller = wait_with_pump(rx).unwrap();
        let web = controller.CoreWebView2().unwrap();
        let p: ICoreWebView2Profile7 = web.cast::<ICoreWebView2_13>().unwrap().Profile().unwrap().cast().unwrap();
        for (name, id) in [
            ("adblock", "gighmmpiobklfepjocnamgkkbiglidom"),
            ("adblockplus", "cfhdojbkjhnklbpkdaibdccddilifddb"),
            ("ubolite", "ddkjiahejlhfcafbddmgiahcphecmpfh"),
            ("bitwarden", "nngceckbapebfimnlniiiahkandclblb"),
            ("tampermonkey", "dhdgffkkebhmkfjojejmpbldmpobfkfo"),
            ("darkreader", "eimadpbcbfnmbkopoojfekhnkhdbieeh"),
        ] {
            let t = Instant::now();
            let pending = match extensions::download(id, version.split(' ').next().unwrap(), "fr") {
                Ok(p) => p,
                Err(e) => { println!("{name}: DOWNLOAD {e} after {:?}", t.elapsed()); continue }
            };
            println!("{name}: downloaded in {:?}", t.elapsed());
            let Some(folder) = extensions::accept(&pending) else { println!("{name}: ACCEPT failed"); continue };
            let t = Instant::now();
            let (tx, rx) = mpsc::channel();
            p.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| { let _ = tx.send((r, e.is_some())); Ok(()) }))).unwrap();
            let r = wait_with_pump(rx).unwrap();
            println!("{name}: ENGINE {r:?} in {:?}", t.elapsed());
        }
    }
}
