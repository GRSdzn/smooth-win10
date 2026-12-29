//! Windows VPN profiles only. Windows owns sign-in, credentials and policy.
//! Profile data is kept in memory only for the network flyout. RAS handles
//! and phonebook paths never leave the worker which obtained them.
use std::mem::size_of;
use windows::core::PCWSTR;
use windows::Win32::NetworkManagement::Rras::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Offline,
    Online(u128),
    Changing,
    Unavailable,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub shared: bool,
    pub id: u128,
    pub status: Status,
}

// The network state may appear in diagnostic assertions.
impl std::fmt::Debug for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VpnProfile").field("shared", &self.shared).finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct List {
    pub items: Vec<Profile>,
    pub incomplete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Changed,
    Cancelled,
    Unavailable,
}

struct Entry {
    item: Profile,
    record: RASENTRYNAMEW,
    active: Option<HRASCONN>,
}

fn read_rows<T: Default + Clone>(mut request: impl FnMut(&mut [T], &mut u32, &mut u32) -> u32) -> Option<Vec<T>> {
    let mut len = 4;
    for _ in 0..3 {
        if len > 4096 {
            return None;
        }
        let mut buf = vec![T::default(); len];
        let mut size = (len * size_of::<T>()) as u32;
        let mut count = 0;
        match request(&mut buf, &mut size, &mut count) {
            0 if count as usize <= len => {
                buf.truncate(count as usize);
                return Some(buf);
            }
            ERROR_BUFFER_TOO_SMALL if size as usize > len * size_of::<T>() => len = (size as usize).div_ceil(size_of::<T>()),
            _ => return None,
        }
    }
    None
}

fn profiles() -> Option<Vec<RASENTRYNAMEW>> {
    read_rows(|rows: &mut [RASENTRYNAMEW], size, count| unsafe {
        rows[0].dwSize = size_of::<RASENTRYNAMEW>() as u32;
        RasEnumEntriesW(PCWSTR::null(), PCWSTR::null(), Some(rows.as_mut_ptr()), size, count)
    })
}

fn connections() -> Option<Vec<RASCONNW>> {
    read_rows(|rows: &mut [RASCONNW], size, count| unsafe {
        rows[0].dwSize = size_of::<RASCONNW>() as u32;
        RasEnumConnectionsW(Some(rows.as_mut_ptr()), size, count)
    })
}

fn text(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|v| *v == 0)?;
    String::from_utf16(&buf[..end]).ok()
}

fn book(record: &RASENTRYNAMEW) -> PCWSTR {
    if record.szPhonebookPath[0] == 0 {
        PCWSTR::null()
    } else {
        PCWSTR(record.szPhonebookPath.as_ptr())
    }
}

fn details(record: &RASENTRYNAMEW) -> Option<(u32, u128)> {
    let unit = size_of::<RASENTRYW>();
    let mut size = unit as u32;
    // Additional numbers, if present, follow RASENTRYW. Keep the allocation
    // aligned for the structure and bound retries if a profile is changing.
    for _ in 0..3 {
        let n = (size as usize).div_ceil(unit);
        if !(1..=64).contains(&n) {
            return None;
        }
        let mut data = vec![RASENTRYW::default(); n];
        data[0].dwSize = unit as u32;
        size = (unit * n) as u32;
        let rc = unsafe { RasGetEntryPropertiesW(book(record), PCWSTR(record.szEntryName.as_ptr()), Some(data.as_mut_ptr()), &mut size, None, None) };
        match rc {
            0 => return Some((data[0].dwType, data[0].guidId.to_u128())),
            ERROR_BUFFER_TOO_SMALL if size as usize > unit * n => continue,
            _ => return None,
        }
    }
    None
}

fn active(entry: &Profile, rows: Option<&[RASCONNW]>) -> (Status, Option<HRASCONN>) {
    let Some(rows) = rows else { return (Status::Unavailable, None) };
    if entry.id == 0 {
        return (Status::Unavailable, None);
    }
    let mut matches = rows.iter().filter(|r| r.guidEntry.to_u128() == entry.id);
    let Some(r) = matches.next() else {
        // An older connection without an entry GUID must not be redialled
        // or disconnected by name alone.
        if rows.iter().any(|r| r.guidEntry.to_u128() == 0 && text(&r.szEntryName).is_some_and(|s| s.eq_ignore_ascii_case(&entry.name))) {
            return (Status::Unavailable, None);
        }
        return (Status::Offline, None);
    };
    if matches.next().is_some() || text(&r.szEntryName).as_deref() != Some(&entry.name) {
        return (Status::Unavailable, None);
    }
    let h = r.hrasconn;
    let mut status = RASCONNSTATUSW { dwSize: size_of::<RASCONNSTATUSW>() as u32, ..Default::default() };
    if h.is_invalid() || unsafe { RasGetConnectStatusW(h, &mut status) } != 0 {
        return (Status::Unavailable, None);
    }
    if status.rasconnstate != RASCS_Connected {
        return (Status::Changing, None);
    }
    let correlation = r.guidCorrelationId.to_u128();
    let luid = (u128::from(r.luid.HighPart as u32) << 32) | u128::from(r.luid.LowPart);
    let token = if correlation != 0 { correlation } else { luid };
    if token == 0 {
        return (Status::Unavailable, None);
    }
    (Status::Online(token), Some(h))
}

fn snapshot() -> (Vec<Entry>, bool) {
    let Some(records) = profiles() else { return (vec![], true) };
    if records.is_empty() {
        return (vec![], false);
    }
    let rows = connections();
    let mut incomplete = rows.is_none();
    let mut list = Vec::new();
    for record in records {
        let Some(name) = text(&record.szEntryName).filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control)) else {
            incomplete = true;
            continue;
        };
        if !record.szPhonebookPath.contains(&0) {
            incomplete = true;
            continue;
        }
        let Some((kind, id)) = details(&record) else {
            incomplete = true;
            continue;
        };
        if kind != RASET_Vpn {
            continue;
        }
        let mut item = Profile { name, id, shared: record.dwFlags & REN_AllUsers != 0, status: Status::Offline };
        let (status, active) = active(&item, rows.as_deref());
        item.status = status;
        list.push(Entry { item, record, active });
    }
    for i in 0..list.len() {
        let p = &list[i].item;
        if list.iter().enumerate().any(|(j, e)| j != i && (e.item.id == p.id || (e.item.shared == p.shared && e.item.name == p.name))) {
            list[i].item.status = Status::Unavailable;
            list[i].active = None;
            incomplete = true;
        }
    }
    (list, incomplete)
}

pub fn read() -> List {
    let (entries, incomplete) = snapshot();
    List { items: entries.into_iter().map(|e| e.item).collect(), incomplete }
}

fn actionable(stored: &Profile, current: &Profile) -> bool {
    stored.id != 0 && stored == current && matches!(current.status, Status::Offline | Status::Online(_))
}

/// Called by the dedicated gesture worker. Never use a cached handle or
/// turn a stale Connect press into Disconnect after an external change.
pub fn change(wanted: &Profile) -> Outcome {
    let (entries, _) = snapshot();
    let Some(entry) = entries.into_iter().find(|e| actionable(wanted, &e.item)) else { return Outcome::Unavailable };
    match (entry.item.status, entry.active) {
        (Status::Offline, None) => {
            let mut dialog = RASDIALDLG { dwSize: size_of::<RASDIALDLG>() as u32, ..Default::default() };
            let ok = unsafe { RasDialDlgW(book(&entry.record), PCWSTR(entry.record.szEntryName.as_ptr()), PCWSTR::null(), &mut dialog) }.as_bool();
            if ok {
                Outcome::Changed
            } else if dialog.dwError == 0 || dialog.dwError == ERROR_USER_DISCONNECTION || dialog.dwError == 1223 {
                Outcome::Cancelled
            } else {
                Outcome::Unavailable
            }
        }
        (Status::Online(_), Some(h)) => {
            if unsafe { RasHangUpW(h) } == 0 {
                Outcome::Changed
            } else {
                Outcome::Unavailable
            }
        }
        _ => Outcome::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Profile {
        Profile { name: "Workspace".into(), id: 9, shared: false, status: Status::Offline }
    }

    #[test]
    fn exact_identity_scope_and_session_are_required() {
        let a = sample();
        assert!(actionable(&a, &a));
        let on = Profile { status: Status::Online(10), ..a.clone() };
        assert!(actionable(&on, &on));
        assert!(!actionable(&on, &Profile { status: Status::Online(11), ..on.clone() }));
        for b in [on, Profile { id: 3, ..a.clone() }, Profile { shared: true, ..a.clone() }, Profile { name: "Other".into(), ..a.clone() }, Profile { status: Status::Unavailable, ..a.clone() }] {
            assert!(!actionable(&a, &b));
            assert!(!actionable(&b, &a));
        }
        assert!(!format!("{a:?}").contains(&a.name));
    }

    #[test]
    fn no_active_connection_and_failed_query_are_distinct() {
        assert_eq!(active(&sample(), Some(&[])).0, Status::Offline);
        assert_eq!(active(&sample(), None).0, Status::Unavailable);
        let mut old = RASCONNW::default();
        for (c, u) in old.szEntryName.iter_mut().zip(sample().name.encode_utf16()) {
            *c = u
        }
        assert_eq!(active(&sample(), Some(&[old])).0, Status::Unavailable);
        assert_eq!(text(&[65, 66]), None);
    }

    #[test]
    fn ras_arrays_can_grow_but_cannot_exceed_the_provided_buffer() {
        let result = read_rows::<u64>(|buf, size, count| {
            if buf.len() == 4 {
                *size = 72;
                return ERROR_BUFFER_TOO_SMALL;
            }
            *count = 7;
            0
        });
        assert_eq!(result.unwrap().len(), 7);
        assert!(read_rows::<u32>(|_, _, n| {
            *n = 100;
            0
        })
        .is_none());
        assert!(read_rows::<u32>(|_, n, _| {
            *n = u32::MAX;
            ERROR_BUFFER_TOO_SMALL
        })
        .is_none());
    }

    #[test]
    #[ignore = "read-only Windows VPN inventory, reports counts only"]
    fn native_profile_count() {
        let list = read();
        let personal = list.items.iter().filter(|i| !i.shared).count();
        let shared = list.items.len() - personal;
        let connected = list.items.iter().filter(|i| matches!(i.status, Status::Online(_))).count();
        let usable = list.items.iter().filter(|i| actionable(i, i)).count();
        eprintln!("Windows VPN personal={personal} shared={shared} connected={connected} actionable={usable} incomplete={}", list.incomplete);
        assert!(!list.incomplete);
        assert!(list.items.iter().all(|i| !i.name.is_empty()));
    }
}
