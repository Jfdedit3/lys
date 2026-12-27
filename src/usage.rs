//! What Lys and its pages use: memory, processor and battery.
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};
use webview2_com::{GetProcessExtendedInfosCompletedHandler, Microsoft::Web::WebView2::Win32::*, take_pwstr};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{BOOL, Interface, PWSTR, Result},
};

/// A tab above this is worth a warning.
pub const HIGH_MEMORY: u64 = 800 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    /// The window of Lys itself.
    Lys,
    Browser,
    Graphics,
    /// Pages, and the extensions that run like pages.
    Page,
    Other,
}
pub struct Process {
    part: Part,
    id: u32,
    memory: u64,
    /// Processor time since it started, in units of 100 ns.
    time: u64,
    /// Number and address of the pages it draws, whole or in part.
    pages: Vec<(u32, String)>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Share {
    pub memory: u64,
    /// Part of the whole processor, from 0 to 100.
    pub processor: f32,
}
impl Share {
    pub fn add(&mut self, o: Share) {
        self.memory += o.memory;
        self.processor += o.processor;
    }
}

#[derive(Default)]
pub struct Usage {
    at: Option<Instant>,
    times: HashMap<u32, u64>,
    /// By number of the main frame.
    pages: HashMap<u32, (Share, String)>,
    parts: HashMap<Part, Share>,
}
impl Usage {
    pub fn update(&mut self, v: Vec<Process>) {
        let seconds = self.at.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32());
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let before = std::mem::replace(&mut self.times, v.iter().map(|p| (p.id, p.time)).collect());
        self.pages.clear();
        self.parts.clear();
        for p in v {
            let spent = before.get(&p.id).map_or(0, |t| p.time.saturating_sub(*t)) as f32 / 1e7;
            let processor = if seconds > 0.0 { (spent / seconds / cores * 100.0).min(100.0) } else { 0.0 };
            if p.pages.is_empty() {
                let part = if p.part == Part::Page { Part::Other } else { p.part };
                self.parts.entry(part).or_default().add(Share { memory: p.memory, processor });
                continue;
            }
            // Several tabs of one site often share a process.
            let n = p.pages.len();
            let each = Share { memory: p.memory / n as u64, processor: processor / n as f32 };
            for (id, url) in p.pages {
                self.pages.entry(id).or_insert_with(|| (Share::default(), url)).0.add(each);
            }
        }
    }
    pub fn page(&self, frame: u32) -> Option<Share> {
        self.pages.get(&frame).map(|p| p.0)
    }
    pub fn part(&self, part: Part) -> Share {
        self.parts.get(&part).copied().unwrap_or_default()
    }
    /// Pages that are not one of these, such as those of extensions.
    pub fn others(&self, known: &HashSet<u32>) -> Vec<(&str, Share)> {
        self.pages.iter().filter(|p| !known.contains(p.0)).map(|(_, (s, url))| (url.as_str(), *s)).collect()
    }
}

/// Asks the engine which process draws which page, then measures them all.
pub fn measure(env: &ICoreWebView2Environment, then: impl FnOnce(Vec<Process>) + 'static) -> Result<()> {
    let done = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
        let mut v = vec![];
        if let Some(list) = list {
            let mut n = 0;
            unsafe { list.Count(&mut n)? };
            v.extend((0..n).filter_map(|i| unsafe { list.GetValueAtIndex(i) }.ok()).filter_map(|p| read(&p).ok()));
        }
        let (memory, time) = counters(unsafe { GetCurrentProcess() });
        v.push(Process { part: Part::Lys, id: std::process::id(), memory, time, pages: vec![] });
        then(v);
        Ok(())
    }));
    unsafe { env.cast::<ICoreWebView2Environment13>()?.GetProcessExtendedInfos(&done) }
}
fn read(p: &ICoreWebView2ProcessExtendedInfo) -> Result<Process> {
    let (mut id, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
    let mut pages: Vec<(u32, String)> = vec![];
    unsafe {
        let info = p.ProcessInfo()?;
        info.ProcessId(&mut id)?;
        info.Kind(&mut kind)?;
        let frames = p.AssociatedFrameInfos()?.GetIterator()?;
        let mut more = BOOL(0);
        frames.HasCurrent(&mut more)?;
        while more.as_bool() {
            let page = root(frames.GetCurrent()?)?;
            if !pages.iter().any(|x| x.0 == page.0) {
                pages.push(page);
            }
            frames.MoveNext(&mut more)?;
        }
    }
    let part = match kind {
        COREWEBVIEW2_PROCESS_KIND_BROWSER => Part::Browser,
        COREWEBVIEW2_PROCESS_KIND_RENDERER => Part::Page,
        COREWEBVIEW2_PROCESS_KIND_GPU => Part::Graphics,
        _ => Part::Other,
    };
    let id = id as u32;
    let (memory, time) = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).map_or((0, 0), |h| {
            let c = counters(h);
            let _ = CloseHandle(h);
            c
        })
    };
    Ok(Process { part, id, memory, time, pages })
}
/// The page that holds a frame.
fn root(frame: ICoreWebView2FrameInfo) -> Result<(u32, String)> {
    let mut frame = frame.cast::<ICoreWebView2FrameInfo2>()?;
    unsafe {
        while let Ok(up) = frame.ParentFrameInfo() {
            frame = up.cast()?;
        }
        let (mut id, mut url) = (0, PWSTR::null());
        frame.FrameId(&mut id)?;
        frame.Source(&mut url)?;
        Ok((id, take_pwstr(url)))
    }
}
/// Memory that no other process shares, as in the task manager of Windows, and processor time.
fn counters(h: HANDLE) -> (u64, u64) {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size, ..Default::default() };
    let [mut start, mut end, mut system, mut user] = [FILETIME::default(); 4];
    let time = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    unsafe {
        let _ = K32GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size);
        let _ = GetProcessTimes(h, &mut start, &mut end, &mut system, &mut user);
    }
    // Some copies of Windows fill the older counters and leave the private working set at zero.
    let memory =
        [m.PrivateWorkingSetSize, m.PrivateUsage, m.WorkingSetSize].into_iter().find(|n| *n > 0).unwrap_or(0) as u64;
    (memory, time(system) + time(user))
}

/// Memory of Lys and of the engine processes that belong to it.
pub fn app_memory() -> u64 {
    let me = std::process::id();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return counters(unsafe { GetCurrentProcess() }).0;
    };
    let mut entries = vec![];
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                entries.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    let mut ids = vec![me];
    let mut i = 0;
    while i < ids.len() {
        let parent = ids[i];
        let children: Vec<u32> = entries.iter().filter(|e| e.1 == parent && !ids.contains(&e.0)).map(|e| e.0).collect();
        ids.extend(children);
        i += 1;
    }
    ids.into_iter()
        .map(|id| unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).map_or(0, |h| {
                let memory = counters(h).0;
                let _ = CloseHandle(h);
                memory
            })
        })
        .sum()
}
/// Part of the memory of the computer in use, from 0 to 100.
pub fn memory_load() -> u32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m.dwMemoryLoad
}
/// Charge of the battery while the computer runs on it.
pub fn battery() -> Option<u8> {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut p).ok()? };
    (p.ACLineStatus == 0 && p.BatteryLifePercent <= 100).then_some(p.BatteryLifePercent)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_a_process_between_its_pages() {
        let process = |id, memory, pages: &[u32]| Process {
            part: Part::Page,
            id,
            memory,
            time: 0,
            pages: pages.iter().map(|p| (*p, String::new())).collect(),
        };
        let mut u = Usage::default();
        u.update(vec![process(1, 100, &[7, 8]), process(2, 30, &[7]), process(3, 5, &[])]);
        assert_eq!((u.page(7).unwrap().memory, u.page(8).unwrap().memory), (80, 50));
        assert_eq!(u.part(Part::Other).memory, 5);
        assert_eq!(u.others(&HashSet::from([7])).len(), 1);
        assert!(counters(unsafe { GetCurrentProcess() }).0 > 100_000 && memory_load() > 0);
        assert!(app_memory() > 100_000);
    }
}
