//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.

pub fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ł' => 'l',
        'ń' | 'ñ' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'ś' | 'š' | 'ß' => 's',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// Higher is better; `None` when `query` does not match. Every query word must match somewhere.
pub fn score(query: &str, name: &str) -> Option<i32> {
    Query::new(query).score(name)
}

/// Fold typed words once per keystroke, not once for every shortcut, alias,
/// settings page and open window.
pub struct Query {
    words: Vec<Vec<char>>,
}
impl Query {
    pub fn new(s: &str) -> Self {
        Self { words: s.split_whitespace().map(|w| w.chars().map(fold).collect()).collect() }
    }

    pub fn score(&self, name: &str) -> Option<i32> {
        if self.words.is_empty() {
            return None;
        }
        // Most catalogue names fit in this stack buffer. Use the same
        // scoring path for Unicode and long names without truncating them.
        if name.len() <= 128 && name.is_ascii() {
            let bytes = name.as_bytes();
            let mut buffer = ['\0'; 128];
            let low = &mut buffer[..bytes.len()];
            for (dst, b) in low.iter_mut().zip(bytes) {
                *dst = char::from(b.to_ascii_lowercase());
            }
            let start = |i: usize| {
                i == 0 || !bytes[i - 1].is_ascii_alphanumeric() || (bytes[i].is_ascii_uppercase() && bytes[i - 1].is_ascii_lowercase()) || (bytes[i].is_ascii_digit() && !bytes[i - 1].is_ascii_digit())
            };
            return self.score_lower(low, &start);
        }
        let name: Vec<char> = name.chars().collect();
        if self.words.iter().any(|q| q.len() > name.len()) {
            return None;
        }
        let low: Vec<char> = name.iter().copied().map(fold).collect();
        let start = |i: usize| i == 0 || !low[i - 1].is_alphanumeric() || (name[i].is_uppercase() && name[i - 1].is_lowercase()) || (low[i].is_ascii_digit() && !low[i - 1].is_ascii_digit());
        self.score_lower(&low, &start)
    }
    fn score_lower(&self, low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
        let mut total = 0;
        for word in &self.words {
            total += word_score(word, low, start)?;
        }
        Some(total - (low.len() as i32) / 4)
    }
}

/// Physical QWERTY/ЙЦУКЕН keys for local app names. Reject commands, paths,
/// mixed scripts and long pastes. Never rewrite the field or a URL.
pub fn other_layout(raw: &str) -> Option<String> {
    const EN: &str = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
    const RU: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю";
    if raw.len() > 128 {
        return None;
    }
    let latin = raw.chars().any(|x| x.is_ascii_alphabetic());
    let (keys, other) = if latin { (EN, RU) } else { (RU, EN) };
    let mut out = String::with_capacity(raw.len());
    let mut letters = 0;
    for c in raw.chars().flat_map(char::to_lowercase) {
        if c == ' ' || c == '-' || c.is_ascii_digit() {
            out.push(c);
            continue;
        }
        let k = keys.chars().position(|key| key == c)?;
        let alt = other.chars().nth(k)?;
        letters += usize::from(c.is_alphabetic() && alt.is_alphabetic());
        out.push(alt);
    }
    (letters >= 3 && out.chars().count() <= 64).then_some(out)
}

#[test]
fn inline_buffer_keeps_word_boundaries_and_long_tails() {
    for name in ["VisualStudioCode", "Visual-Studio-Code", "VisualStudioCode 42", "visual studio code"] {
        assert!(score("vsc", name).is_some());
        assert_eq!(score("code", name), score("code", &format!("{name}{}", " ".repeat(128))).map(|v| v + 32));
    }
    assert!(score("пт", "ПервоеТестирование").is_some());
    assert!(score("tail", &format!("{} tail", "a".repeat(256))).is_some());
    assert!(score("version 42", "Version42").is_some());
}

#[test]
fn wrong_keyboard_layout_is_local_and_conservative() {
    assert_eq!(other_layout("Еудупкфь").as_deref(), Some("telegram"));
    assert_eq!(other_layout("Ghjdjlybr").as_deref(), Some("проводник"));
    assert_eq!(other_layout("Ыегвшщ Сщву").as_deref(), Some("studio code"));
    for s in ["a", "12", "mail@site", "прabc", r"D:\apps", "https://example.test", "$HOME", "ms-settings:display", "2+2", "😅"] {
        assert_eq!(other_layout(s), None, "{s}");
    }
}

fn word_score(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
    let n = q.len();
    if n > low.len() {
        return None;
    }
    let mut best: Option<i32> = None;
    for i in 0..=low.len() - n {
        if low[i] == q[0] && low[i..i + n] == *q {
            let s = if i == 0 && n == low.len() {
                1000
            } else if i == 0 {
                800
            } else if start(i) {
                600
            } else {
                300 - i.min(40) as i32
            };
            if s >= 600 {
                return Some(s + n as i32 * 4);
            }
            best = best.max(Some(s + n as i32 * 4));
        }
    }
    if best.is_some() {
        return best;
    }
    // Initials: "vsc" finds Visual Studio Code.
    if n >= 2 && (0..low.len()).filter(|&i| low[i].is_alphanumeric() && start(i)).map(|i| low[i]).take(n).eq(q.iter().copied()) {
        return Some(500 + n as i32 * 4);
    }
    // Letters in order, starting at a word, without big holes.
    if n < 3 {
        return None;
    }
    (0..low.len())
        .filter(|&i| low[i] == q[0] && start(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = low[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" => ("Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    if q.starts_with("https://") || q.starts_with("http://") {
        return (q.len() > 10).then(|| q.to_string());
    }
    let host = q.split('/').next()?;
    let tld = host.rsplit('.').next()?;
    let known = ["com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs"];
    (host.contains('.') && !host.starts_with('.') && known.contains(&tld)).then(|| format!("https://{q}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).max_by_key(|x| x.0).map(|x| x.1)
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        assert_eq!(as_url("hello world.com"), None);
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
}
