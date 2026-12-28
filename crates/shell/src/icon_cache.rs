//! UI-thread cache shared by the dock, Start and notification surfaces.
//! Workers return a ticket so late replies cannot repopulate invalidated entries.
use smooth_compose::Bitmap;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

type Image = Option<Rc<Bitmap>>;
const MIB: usize = 1024 * 1024;
const MAX_IMAGES: usize = 768;
const MAX_BYTES: usize = 12 * MIB;
// Never fill the worker channel with a second batch of obsolete rows.
pub const WORKERS: usize = 4;
const IN_FLIGHT: usize = WORKERS;
const WAITING: usize = 256;

struct Entry {
    image: Image,
    used: Cell<u64>,
    ticket: Option<u64>,
}

impl Entry {
    fn bytes(&self) -> usize {
        self.image.as_ref().map_or(0, |b| b.bgra.len())
    }
}

#[derive(Default)]
pub struct IconCache {
    items: HashMap<String, Entry>,
    time: Cell<u64>,
    bytes: usize,
    // Hold physical slots until the matching replies arrive. A cache entry
    // can disappear while a Shell lookup is still running.
    loading: Vec<u64>,
    queue: Vec<String>,
}

impl IconCache {
    fn tick(&self) -> u64 {
        let n = self.time.get().wrapping_add(1);
        self.time.set(n);
        n
    }

    pub fn get(&self, key: &str) -> Option<&Image> {
        let item = self.items.get(key)?;
        item.used.set(self.tick());
        Some(&item.image)
    }

    pub fn missing(&self, key: &str) -> bool {
        self.items.get(key).is_some_and(|e| e.ticket.is_none() && e.image.is_none())
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.items.keys()
    }

    fn put(&mut self, key: String, image: Image, ticket: Option<u64>) {
        let item = Entry { image, used: Cell::new(self.tick()), ticket };
        self.bytes += item.bytes();
        if let Some(serial) = ticket {
            self.loading.push(serial);
        }
        if let Some(old) = self.items.insert(key, item) {
            self.bytes -= old.bytes();
        }
    }

    pub fn insert(&mut self, key: String, image: Image) {
        self.put(key, image, None);
    }

    pub fn remove(&mut self, key: &str) {
        self.queue.retain(|k| k != key);
        if let Some(old) = self.items.remove(key) {
            self.bytes -= old.bytes();
        }
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.queue.retain(|k| keep(k));
        self.items.retain(|k, item| {
            if keep(k) {
                return true;
            }
            self.bytes -= item.bytes();
            false
        });
    }

    // Serve the most recently requested batch first. The caller collects one
    // set per frame, so scrolling backwards re-prioritises still visible tiles.
    pub fn enqueue(&mut self, wanted: &mut std::collections::HashSet<String>) {
        self.queue.retain(|k| !wanted.contains(k));
        self.queue.extend(wanted.drain().filter(|k| !self.items.contains_key(k)));
        if self.queue.len() > WAITING {
            self.queue.drain(..self.queue.len() - WAITING);
        }
    }

    pub fn available(&self) -> bool {
        self.loading.len() < IN_FLIGHT
    }

    pub fn next_load(&mut self) -> Option<(String, u64)> {
        while self.available() {
            let key = self.queue.pop()?;
            if !self.items.contains_key(&key) {
                return Some(self.start(key));
            }
        }
        None
    }

    // Grid requests live on their visible strip. Never put them into the
    // global waiting list, even when all workers are busy.
    pub fn tile(&mut self, key: &str) -> Option<(String, u64)> {
        (self.available() && !self.items.contains_key(key)).then(|| self.start(key.to_owned()))
    }

    fn start(&mut self, key: String) -> (String, u64) {
        let ticket = self.tick();
        self.put(key.clone(), None, Some(ticket));
        (key, ticket)
    }

    pub fn finish(&mut self, key: &str, ticket: u64, image: Image) -> bool {
        let Some(at) = self.loading.iter().position(|&id| id == ticket) else { return false };
        self.loading.swap_remove(at);
        let now = self.tick();
        let Some(item) = self.items.get_mut(key).filter(|e| e.ticket == Some(ticket)) else { return false };
        item.ticket = None;
        item.image = image;
        item.used.set(now);
        self.bytes += item.bytes();
        true
    }

    pub fn bitmap_bytes(&self) -> usize {
        self.bytes
    }

    pub fn over_budget(&self) -> bool {
        self.items.len() > MAX_IMAGES || self.bytes > MAX_BYTES
    }

    // Trim in batches. A visible sprite or Start strip owns a second Rc. The
    // live tray and clipboard have their own lifetimes and eviction policies.
    pub fn trim(&mut self, idle: bool, pinned: &[String], start: &[String]) {
        let (limit, budget) = if idle { (384, 6 * MIB) } else { (672, 10 * MIB) };
        if self.items.len() <= limit && self.bytes <= budget {
            return;
        }
        let mut candidates: Vec<_> = self
            .items
            .iter()
            .filter(|(k, e)| e.ticket.is_none() && !k.starts_with("tray:") && !k.starts_with(crate::icons::BIG) && e.image.as_ref().is_none_or(|b| Rc::strong_count(b) == 1))
            .map(|(k, e)| {
                let important = pinned.contains(k) || start.contains(k);
                (important, e.used.get(), k.as_str(), e.bytes())
            })
            .collect();
        candidates.sort_unstable_by_key(|&(pin, stamp, ..)| (pin, stamp));
        let (mut n, mut size) = (self.items.len(), self.bytes);
        let mut evict = Vec::new();
        for (_, _, k, bytes) in candidates {
            if n <= limit && size <= budget {
                break;
            }
            n -= 1;
            size -= bytes;
            evict.push(k.to_owned());
        }
        for k in evict {
            self.items.remove(&k);
        }
        self.bytes = size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bitmap(side: u32) -> Image {
        Some(Bitmap::new(side, side, vec![1; (4 * side * side) as usize]))
    }

    #[test]
    fn crossing_500_never_purges_the_catalogue() {
        for count in [499, 501, 600, 1200] {
            let mut c = IconCache::default();
            let mut loads = 0;
            for i in (0..count).chain((0..count).rev()) {
                let key = i.to_string();
                if c.get(&key).is_some() {
                    continue;
                }
                c.enqueue(&mut [key].into_iter().collect());
                let (id, ticket) = c.next_load().unwrap();
                assert!(c.finish(&id, ticket, bitmap(64)));
                loads += 1;
                if c.over_budget() {
                    c.trim(false, &[], &[]);
                }
                assert!(!c.over_budget());
            }
            eprintln!("{count} icons, forward and reverse: {loads} loads, {} resident, {} bytes", c.items.len(), c.bytes);
            if count <= 600 {
                assert_eq!(loads, count);
            } else {
                assert!(loads <= count * 2 - 672);
            }
            c.trim(true, &[], &[]);
            assert!(c.bytes <= 6 * MIB);
        }
    }

    #[test]
    fn fast_reversals_prioritise_the_latest_visible_icons_without_duplicate_work() {
        use std::collections::HashSet;
        let mut c = IconCache::default();
        let range = |start: usize, n: usize| (start..start + n).map(|i| i.to_string()).collect::<HashSet<_>>();
        let mut issued = HashSet::new();
        c.enqueue(&mut range(0, IN_FLIGHT));
        let mut active = Vec::new();
        while let Some((id, ticket)) = c.next_load() {
            assert!(issued.insert(id.clone()));
            active.push((id, ticket));
        }
        assert_eq!(active.len(), IN_FLIGHT);
        // All workers still have a request. Fling past many tiles, then
        // reverse direction before the old results have arrived.
        for first in (16..1184).step_by(16).chain((48..1184).step_by(16).rev()) {
            c.enqueue(&mut range(first, 16));
            assert!(c.next_load().is_none());
            assert!(c.queue.len() <= WAITING);
        }
        let visible = range(40, IN_FLIGHT);
        c.enqueue(&mut visible.clone());
        c.enqueue(&mut range(0, IN_FLIGHT));
        assert_eq!(c.queue.iter().collect::<HashSet<_>>().len(), c.queue.len());
        let mut first_batch = HashSet::new();
        for (old, ticket) in active.into_iter().rev() {
            assert!(c.finish(&old, ticket, bitmap(16)));
            let (id, _) = c.next_load().unwrap();
            assert!(issued.insert(id.clone()));
            first_batch.insert(id);
        }
        assert_eq!(first_batch, visible);
        assert!(c.next_load().is_none());
        assert_eq!(c.loading.len(), IN_FLIGHT);
    }

    #[test]
    fn bounded_queue_rejects_delayed_and_duplicate_replies() {
        let mut c = IconCache::default();
        c.enqueue(&mut (0..1200).map(|i| i.to_string()).collect());
        assert_eq!(c.queue.len(), WAITING);
        let (key, ticket) = c.next_load().unwrap();
        assert!(!c.missing(&key));
        c.remove(&key);
        c.enqueue(&mut [key.clone()].into_iter().collect());
        let (current, fresh) = c.next_load().unwrap();
        assert_eq!(key, current);
        assert!(!c.finish(&key, ticket, bitmap(1)));
        assert!(c.finish(&key, fresh, None));
        assert!(c.missing(&key));
        assert!(!c.finish(&key, fresh, bitmap(2)));
        while c.next_load().is_some() {}
        assert_eq!(c.loading.len(), IN_FLIGHT);
        c.retain(|_| false);
        assert!(c.queue.is_empty() && !c.available() && c.bytes == 0);
        let ids = c.loading.clone();
        for ticket in ids {
            assert!(!c.finish("discarded", ticket, bitmap(16)));
        }
        assert!(c.loading.is_empty() && c.available() && c.bytes == 0);
    }

    #[test]
    fn invalidation_does_not_fill_the_worker_channel() {
        let mut c = IconCache::default();
        for i in 0..10000 {
            let name = i.to_string();
            assert_eq!(c.tile(&name).is_some(), i < WORKERS);
            c.remove(&name);
        }
        assert!(c.queue.is_empty() && c.items.is_empty() && !c.available());
        let stale = c.loading[0];
        assert!(!c.finish("discarded", stale, None));
        let (_, active) = c.tile("current").unwrap();
        assert!(!c.finish("current", stale, None));
        assert!(!c.available());
        assert!(c.finish("current", active, bitmap(32)));
        assert!(c.available());
    }

    #[test]
    fn trim_respects_active_images_pins_recency_and_tray() {
        let mut c = IconCache::default();
        let visible = bitmap(64);
        c.insert("tray:0".into(), bitmap(64));
        c.insert("visible".into(), visible.clone());
        c.insert("pin".into(), bitmap(64));
        c.insert("hot".into(), bitmap(64));
        for n in 0..400 {
            c.insert(n.to_string(), bitmap(96));
        }
        assert!(c.over_budget());
        let _ = c.get("hot");
        c.trim(false, &["pin".into()], &[]);
        assert!(!c.over_budget() && c.get("0").is_none());
        for key in ["tray:0", "visible", "pin", "hot"] {
            assert!(c.get(key).is_some());
        }
        c.insert("hot".into(), None);
        c.remove("visible");
        assert_eq!(c.bytes, c.items.values().map(Entry::bytes).sum::<usize>());
    }
}
