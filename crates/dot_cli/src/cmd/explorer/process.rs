//! The processes of Explorer: one is the desktop and the taskbar, others are windows of folders.

use std::ffi::c_void;
use std::io::Error;
use std::ptr::null;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use super::registry::wide;

type Handle = *mut c_void;

const TH32CS_SNAPPROCESS: u32 = 2;
const PROCESS_TERMINATE: u32 = 1;
const INVALID_HANDLE: Handle = -1_isize as Handle;

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    id: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> Handle;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
}

pub fn ids() -> Result<Vec<u32>> {
    // SAFETY: takes no pointers.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    ensure!(snapshot != INVALID_HANDLE, Error::last_os_error());

    let mut entry = ProcessEntry {
        size: size_of::<ProcessEntry>() as u32,
        usage: 0,
        id: 0,
        heap: 0,
        module: 0,
        threads: 0,
        parent: 0,
        priority: 0,
        flags: 0,
        exe: [0; 260],
    };
    let mut ids = Vec::new();
    // SAFETY: the snapshot is open until the end, and `entry` has its size in it.
    unsafe {
        let mut found = Process32FirstW(snapshot, &mut entry);
        while found != 0 {
            let len = entry.exe.iter().position(|c| *c == 0).unwrap_or_default();
            if String::from_utf16_lossy(&entry.exe[..len]).eq_ignore_ascii_case("explorer.exe") {
                ids.push(entry.id);
            }
            found = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    Ok(ids)
}

pub fn stop_all() -> Result<()> {
    stop_except(&[])
}

/// Without letting them save anything.
pub fn stop_except(kept: &[u32]) -> Result<()> {
    for id in ids()?.into_iter().filter(|id| !kept.contains(id)) {
        // SAFETY: the process is only used if it could be opened. One of another user cannot, and is left alone.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, id);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }
    Ok(())
}

/// Waits for the desktop and the taskbar. Windows starts them again by itself, mostly.
pub fn wait_for_shell() -> Result<()> {
    const BY_ITSELF: Duration = Duration::from_secs(5);
    const AT_MOST: Duration = Duration::from_secs(20);

    let start = Instant::now();
    let mut is_started = false;
    // The window of the old one may still be there for a moment.
    std::thread::sleep(Duration::from_secs(1));
    while !has_taskbar() {
        if start.elapsed() > BY_ITSELF && !is_started {
            std::process::Command::new("explorer.exe").spawn()?;
            is_started = true;
        }
        ensure!(
            start.elapsed() < AT_MOST,
            "Explorer did not start again: run `explorer.exe`"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    // It is there before it can open windows.
    std::thread::sleep(Duration::from_secs(3));
    Ok(())
}

fn has_taskbar() -> bool {
    // SAFETY: the name ends with NUL, and the title may be null.
    !unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) }.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size that Windows expects: with another one, it finds no processes.
    #[test]
    fn processes_can_be_listed() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(size_of::<ProcessEntry>(), 568);
        ids().unwrap();
    }
}
