//! Isolate Windows 10's notification provider from the taskbar and its recovery process.
//! The parent asks for snapshots over two inherited, anonymous pipes. Closing
//! the request pipe (including on panel exit) ends the worker without polling.
use super::{snapshot, Cmd, Event};
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};
use windows::Win32::System::Pipes::PeekNamedPipe;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

pub const READER: &str = "--read-windows-notes";
const LIMIT: usize = 2 * 1024 * 1024;

fn send(mut out: impl Write, event: Option<Event>) -> io::Result<()> {
    let data = match event {
        // A permission refusal is a valid, empty-of-content reply. A broken
        // pipe or malformed payload must never masquerade as a refusal.
        Some(event) => serde_json::to_vec(&event)?,
        None => vec![],
    };
    if data.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    out.write_all(&(data.len() as u32).to_le_bytes())?;
    out.write_all(&data)?;
    out.flush()
}

fn receive(mut input: impl Read) -> io::Result<Option<Event>> {
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let len = u32::from_le_bytes(length) as usize;
    if len == 0 {
        return Ok(None);
    }
    if len > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len];
    input.read_exact(&mut data)?;
    Ok(Some(serde_json::from_slice(&data)?))
}

fn command(cmd: Option<Cmd>) -> Vec<u8> {
    match cmd {
        None => vec![0],
        Some(Cmd::Look | Cmd::Watch(_)) => vec![1],
        Some(Cmd::Changed) => vec![5],
        Some(Cmd::Dismiss(id, at)) => {
            let mut data = vec![2];
            data.extend(id.to_le_bytes());
            data.extend(at.to_le_bytes());
            data
        }
        Some(Cmd::Clear(stamp)) => {
            let mut data = vec![3];
            data.extend(stamp.to_le_bytes());
            data
        }
    }
}

fn read_command(which: u8, mut input: impl Read) -> io::Result<Option<Cmd>> {
    match which {
        0 => Ok(None),
        1 => Ok(Some(Cmd::Look)),
        5 => Ok(Some(Cmd::Changed)),
        2 => {
            let (mut id, mut at) = ([0; 4], [0; 8]);
            input.read_exact(&mut id)?;
            input.read_exact(&mut at)?;
            Ok(Some(Cmd::Dismiss(u32::from_le_bytes(id), i64::from_le_bytes(at))))
        }
        3 => {
            let mut stamp = [0; 8];
            input.read_exact(&mut stamp)?;
            Ok(Some(Cmd::Clear(u64::from_le_bytes(stamp))))
        }
        _ => Err(io::ErrorKind::InvalidInput.into()),
    }
}

pub fn serve() -> io::Result<()> {
    let (input, output) = (io::stdin(), io::stdout());
    crate::util::check_reader_parent()?;
    unsafe {
        let _ = SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
        RoInitialize(RO_INIT_MULTITHREADED).map_err(io::Error::other)?;
    }
    let mut previous = None;
    let (mut input, mut output) = (input.lock(), output.lock());
    let mut request = [0];
    while input.read_exact(&mut request).is_ok() {
        let cmd = read_command(request[0], &mut input)?;
        let event = snapshot(&mut previous, cmd).map_err(io::Error::other)?;
        send(&mut output, event)?;
    }
    Ok(())
}

// One absolute deadline for the header and payload. The pipe has a single
// reader, so reading only available bytes cannot block on a partial frame.
struct Reply<'a> {
    output: &'a mut std::process::ChildStdout,
    end: Instant,
}

impl Read for Reply<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let pipe = HANDLE(self.output.as_raw_handle());
        loop {
            let left = self.end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let mut available = 0;
            unsafe { PeekNamedPipe(pipe, None, 0, None, Some(&mut available), None) }.map_err(io::Error::other)?;
            let n = buf.len().min(available as usize);
            if n > 0 {
                return self.output.read(&mut buf[..n]);
            }
            std::thread::sleep(left.min(Duration::from_millis(6)));
        }
    }
}

pub(super) struct Reader(Child);

impl Reader {
    fn finish(&mut self) -> bool {
        drop(self.0.stdin.take());
        let end = Instant::now() + Duration::from_millis(250);
        loop {
            match self.0.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
                _ => return false,
            }
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if !self.finish() && matches!(self.0.try_wait(), Ok(None)) {
            // Only the child created below can be terminated. No PID lookup.
            let _ = self.0.kill();
        }
    }
}

pub(super) fn query(child: &mut Option<Reader>, cmd: Option<Cmd>) -> io::Result<Option<Event>> {
    let child = match child {
        Some(c) => c,
        None => child.insert(Reader(Command::new(std::env::current_exe()?).arg(READER).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?)),
    };
    let end = Instant::now() + Duration::from_secs(4);
    child.0.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write_all(&command(cmd))?;
    receive(Reply { output: child.0.stdout.as_mut().ok_or(io::ErrorKind::BrokenPipe)?, end })
}

/// Opt-in diagnostic. Never prints identifiers, counts, or text.
pub fn check_reader() -> bool {
    let mut child = None;
    if !matches!(query(&mut child, Some(Cmd::Look)), Ok(Some(Event::All { .. }))) {
        return false;
    }
    for i in 0..8 {
        let look = i % 2 == 0;
        let reply = query(
            &mut child,
            if look {
                Some(Cmd::Look)
            } else if i % 4 == 1 {
                Some(Cmd::Changed)
            } else {
                None
            },
        );
        if !matches!(reply, Ok(Some(Event::All { .. }))) && (look || !matches!(reply, Ok(None))) {
            return false;
        }
    }
    child.is_some_and(|mut c| c.finish())
}

#[cfg(test)]
mod tests {
    use super::super::Note;
    use super::*;
    #[test]
    fn mutations_require_complete_explicit_commands() {
        for cmd in [None, Some(Cmd::Look), Some(Cmd::Changed), Some(Cmd::Dismiss(123, 4567)), Some(Cmd::Clear(0x1020304050607080))] {
            let bytes = command(cmd);
            assert_eq!(read_command(bytes[0], &bytes[1..]).unwrap(), cmd);
        }
        assert!(read_command(2, &[1, 2, 3][..]).is_err());
        for len in 0..8 {
            assert!(read_command(3, &[0; 8][..len]).is_err());
        }
        assert!(read_command(4, &[][..]).is_err());
    }
    #[test]
    fn disconnected_or_oversized_is_not_an_empty_inbox() {
        for data in [&[][..], &[8, 0, 0, 0, 12], &u32::MAX.to_le_bytes()] {
            assert!(receive(data).is_err());
        }
        let mut bytes = vec![];
        send(&mut bytes, None).unwrap();
        assert_eq!(receive(&bytes[..]).unwrap(), None);
        bytes.clear();
        send(&mut bytes, Some(Event::All { notes: vec![], fresh: vec![], total: 0, clear: super::super::ClearResult::Idle })).unwrap();
        assert_eq!(receive(&bytes[..]).unwrap(), Some(Event::All { notes: vec![], fresh: vec![], total: 0, clear: super::super::ClearResult::Idle }));
        bytes.clear();
        send(&mut bytes, Some(Event::Denied)).unwrap();
        assert_eq!(receive(&bytes[..]).unwrap(), Some(Event::Denied));
        assert!(receive(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn bounded_windows_page_fits_even_with_json_escaping() {
        let note = Note {
            id: u32::MAX,
            at: i64::MAX,
            revision: i64::MIN,
            face: None,
            link: None,
            app: "\u{1}".repeat(256),
            aumid: "\u{2}".repeat(512),
            title: "\u{3}".repeat(1024),
            body: "\u{4}".repeat(3072),
        };
        let mut buf = vec![];
        send(
            &mut buf,
            Some(Event::All {
                notes: vec![note; super::super::MAX_NOTES],
                fresh: vec![u32::MAX; super::super::MAX_NOTES],
                total: super::super::MAX_NOTES as u32,
                clear: super::super::ClearResult::Idle,
            }),
        )
        .unwrap();
        assert!(buf.len() < LIMIT);
    }

    #[test]
    fn text_cannot_supply_a_launch_target() {
        let mut n = Note { id: 8, app: "App".into(), aumid: String::new(), title: "Загрузка".into(), body: "1\n2".into(), at: 9, revision: 42, face: None, link: Some("example".into()) };
        let mut bytes = vec![];
        send(&mut bytes, Some(Event::All { notes: vec![n.clone()], fresh: vec![8], total: 1, clear: super::super::ClearResult::Idle })).unwrap();
        n.link = None;
        assert_eq!(receive(&bytes[..]).unwrap(), Some(Event::All { notes: vec![n], fresh: vec![8], total: 1, clear: super::super::ClearResult::Idle }));
    }
}
