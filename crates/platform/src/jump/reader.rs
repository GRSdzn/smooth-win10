//! One short-lived, read-only Shell query per menu. No titles, URLs or
//! identifiers are written to the command line or persisted in the profile.
use super::{entries, history_enabled, native, Entry, Request};
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Weak;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};
use windows::Win32::System::Pipes::PeekNamedPipe;
use windows::Win32::System::Threading::{WaitForSingleObject, CREATE_NO_WINDOW};

pub const READER: &str = "--read-jump-list";
const LIMIT: usize = 512 * 1024;

pub fn serve() -> io::Result<()> {
    crate::util::check_reader_parent()?;
    let mut id = String::new();
    io::stdin().take(513).read_to_string(&mut id)?;
    if !super::app_id(&id) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    unsafe {
        let _ = SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(io::Error::other)?;
    }
    let items = native::read(&id, history_enabled());
    unsafe {
        CoUninitialize();
    }
    let data = serde_json::to_vec(&items)?;
    if data.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    io::stdout().lock().write_all(&data)
}

fn receive(child: &mut Child, pending: &Weak<Request>) -> io::Result<Vec<native::Raw>> {
    let process = HANDLE(child.as_raw_handle());
    let output = child.stdout.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
    let handle = HANDLE(output.as_raw_handle());
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        if pending.strong_count() == 0 || Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut available = 0;
        if unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut available), None) }.is_err() || available == 0 {
            if unsafe { WaitForSingleObject(process, 12) } == windows::Win32::Foundation::WAIT_OBJECT_0 {
                // All writes have completed. Account for the last chunk that
                // may have arrived between the peek and the process exit.
                if unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut available), None) }.is_err() || available == 0 {
                    break;
                }
            } else {
                continue;
            }
        }
        let n = (available as usize).min(buffer.len());
        if bytes.len() + n > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        output.read_exact(&mut buffer[..n])?;
        bytes.extend_from_slice(&buffer[..n]);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

/// Invoked on a background thread. Closing the menu drops the only strong
/// reference and cancels a stale or unresponsive Shell query.
pub fn query(pending: &Weak<Request>) -> io::Result<Vec<Entry>> {
    // A previous reader is cancelled as soon as its menu disappears. Never
    // stack helper processes if the user opens several menus in succession.
    static READER_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = READER_GATE.lock().unwrap_or_else(|e| e.into_inner());
    let id = pending.upgrade().ok_or(io::ErrorKind::Interrupted)?.id.clone();
    let mut child = Command::new(std::env::current_exe()?).arg(READER).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let result = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe).map_err(io::Error::from).and_then(|mut s| s.write_all(id.as_bytes())).and_then(|()| receive(&mut child, pending));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let raw = result?;
    if !status.success() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    drop(_guard);
    Ok(pending.upgrade().map_or_else(Vec::new, |request| entries(&request, raw)))
}
