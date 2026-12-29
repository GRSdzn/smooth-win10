//! Build a plain-text index only while the settings finder is open. The
//! positions come from the normal dry layout at the current width. We keep
//! no callbacks, app names, input values or URLs in the index.
use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

const ROW: f32 = 52.0;

#[derive(Default)]
pub(crate) struct Navigation {
    pub last: Option<Page>,
    pub offsets: BTreeMap<Page, f32>,
    pub focus: Option<(Page, f32)>,
    pub selected: usize,
    index: RefCell<Index>,
}

#[derive(Default)]
struct Index {
    width: f32,
    entries: Vec<Entry>,
    query: String,
    matches: Vec<usize>,
}
struct Entry {
    page: Page,
    top: f32,
    title: String,
    detail: String,
    name: String,
    tags: String,
    keywords: String,
    root: bool,
}
fn normalized(s: &str) -> String {
    s.chars().map(smooth_core::search::fold).collect()
}
fn aliases(title: &str) -> &'static str {
    use smooth_core::i18n::{polish, russian};
    use std::collections::HashMap;
    use std::sync::OnceLock;
    type Aliases = HashMap<&'static str, &'static str>;
    static LANGUAGES: [OnceLock<Aliases>; 3] = [const { OnceLock::new() }; 3];
    let locale = if russian() { 2 } else { usize::from(polish()) };
    LANGUAGES[locale]
        .get_or_init(|| {
            [
                ("Start with Windows", "startup autostart sign in login автозапуск автозагрузка вход запуск logowanie uruchamianie"),
                ("Replace the taskbar on launch", "taskbar replacement replace задача замена панели задач zastąp pasek zadań"),
                ("Hide by itself", "auto hide autohide автоскрытие скрывать прятать ukrywanie"),
                ("Menus and settings", "settings menu transparent opacity blur glass прозрачность меню пуск размытие центр уведомлений tło menu rozmycie ustawienia"),
                ("Module glass", "glass opacity acrylic transparency blur стекло прозрачность размытие szkło przezroczystość rozmycie"),
                ("Now playing on the bar", "player music video плеер музыка видео odtwarzacz muzyka"),
                ("Quick actions", "wifi bluetooth tiles quick action buttons плитки кнопки вайфай блютуз быстрые действия kafelki przyciski"),
                ("Scroll speed", "scroll touchpad прокрутка скролл жесты тачпад przewijanie gładzik"),
                ("Volume step", "wheel audio sound громкость колесо звук głośność dźwięk"),
                ("Custom tray", "overflow tray hidden icons скрытые значки трей zasobnik"),
                ("Battery percentage", "battery percent power заряд аккумулятор батарея процент energia bateria"),
                ("Increase contrast", "high contrast visibility accessibility контраст контрастность читаемость доступность kontrast dostępność"),
                ("Measure for 15 seconds", "diagnostics performance resources memory cpu ram нагрузка производительность ресурсы замер память диагностика wydajność pamięć pomiar"),
                ("On reveal", "air focus glide wave dock glass появление анимация"),
                ("On hide", "air focus glide wave dock glass скрытие анимация"),
                ("Keys and mouse", "shortcuts keys hotkeys сочетания хоткеи клавиши klawisze skróty"),
                ("Middle-click on an app", "middle click mouse wheel мышь колесико средняя кнопка mysz przycisk"),
                ("Number pinned apps", "numbers numeric ctrl+1 цифровые цифры номер numery"),
                ("Playback in previews", "media playback музыка плеер миниатюры odtwarzacz"),
                ("Style file", "export import file profile экспорт импорт файл profil plik eksport import"),
                ("Style profiles", "theme presets профили темы пресеты motywy"),
                ("Banners in Smooth", "telegram toast popup сообщения баннеры оповещения уведомления wiadomości"),
                ("Window requests attention", "telegram flash alert вспышка мигает телеграм сообщение miga powiadomienie"),
                ("Banners only on the main screen", "projector monitor second screen проектор второй монитор трансляция показ презентация drugi monitor prezentacja"),
                ("Try the other keyboard layout", "layout keyboard language язык клавиатура раскладка język"),
            ]
            .into_iter()
            .map(|(key, words)| (tr(key), words))
            .collect()
        })
        .get(title)
        .copied()
        .unwrap_or("")
}
pub(super) struct Collector {
    page: Page,
    section: String,
    entries: Vec<Entry>,
}
impl Collector {
    fn new(page: Page) -> Self {
        Self { page, section: String::new(), entries: vec![] }
    }
    pub(super) fn add(&mut self, top: f32, title: &str, sub: &str, section: bool) {
        if title.is_empty() {
            return;
        }
        if section {
            self.section = title.to_owned();
        }
        let name = page(self.page).1;
        let detail = if section || self.section.is_empty() || name == self.section { name.to_owned() } else { format!("{name} · {}", self.section) };
        self.entries.push(Entry::new(self.page, top, title, detail, sub, false));
    }
    pub(super) fn shortcut(&mut self, key: &str) {
        if let Some(last) = self.entries.last_mut() {
            last.keywords.push(' ');
            last.keywords.push_str(&normalized(key));
            last.keywords.push(' ');
            last.keywords.push_str(&normalized(&key.replace('+', " ")));
        }
    }
    pub(super) fn choices(&mut self, items: &[Pick]) {
        if let Some(last) = self.entries.last_mut() {
            for (s, _, _) in items {
                last.keywords.push(' ');
                last.keywords.push_str(&normalized(s));
            }
        }
    }
}

impl Index {
    fn build(ui: &mut Ui, width: f32) -> Self {
        let mut entries = Vec::new();
        for p in pages() {
            let name = page(p).1;
            entries.push(Entry::new(p, 0.0, name, tr("Settings").to_owned(), "", true));
            let mut list = List { ui, a: rect(0.0, 0.0, width, 1e5), dry: true, pixels_only: false, catalog: Some(Collector::new(p)) };
            rows(&mut list, p);
            if let Some(index) = list.catalog {
                entries.extend(index.entries);
            }
        }
        let matches = entries.iter().enumerate().filter_map(|(i, e)| e.root.then_some(i)).collect();
        Self { width, entries, matches, query: String::new() }
    }

    fn filter(&mut self, query: &str) {
        let q = query.trim();
        if self.query == q {
            return;
        }
        self.query = q.to_owned();
        if q.is_empty() {
            self.matches = self.entries.iter().enumerate().filter_map(|(i, e)| e.root.then_some(i)).collect();
            return;
        }
        let q = normalized(q);
        let words: Vec<_> = q.split_whitespace().collect();
        let mut found = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if words.iter().all(|w| e.keywords.contains(w)) {
                // A specific synonym (for example "заряд") beats an
                // incidental mention in an unrelated, longer label.
                let rank = if e.name == q {
                    0
                } else if e.tags.split_whitespace().any(|tag| tag == q) {
                    1
                } else if e.name.starts_with(&q) {
                    2
                } else if e.name.contains(&q) {
                    3
                } else if words.iter().any(|w| e.name.contains(w)) {
                    4
                } else {
                    5
                };
                found.push((rank, !e.root, i));
            }
        }
        found.sort_unstable();
        self.matches = found.into_iter().map(|(_, _, i)| i).collect();
    }
}

impl Navigation {
    pub fn reset(&mut self) {
        self.selected = 0;
        *self.index.get_mut() = Index::default();
    }
    pub fn count(&self, query: &str) -> usize {
        let mut index = self.index.borrow_mut();
        index.filter(query);
        index.matches.len()
    }
    pub fn action(&self, query: &str) -> Option<Act> {
        let mut index = self.index.borrow_mut();
        index.filter(query);
        let entry = index.entries.get(*index.matches.get(self.selected)?)?;
        Some(entry.action())
    }
    pub fn chosen(&self) -> Option<String> {
        let index = self.index.borrow();
        let item = index.entries.get(*index.matches.get(self.selected)?)?;
        Some(format!("{}, {}", item.title, item.detail))
    }
}
impl Entry {
    fn new(page: Page, top: f32, title: &str, detail: String, sub: &str, root: bool) -> Self {
        let name = normalized(title);
        let tags = normalized(aliases(title));
        let mut keywords = format!("{name} {tags}");
        if !root {
            keywords.push(' ');
            keywords.push_str(&normalized(&format!("{detail} {sub}")));
        }
        Self { page, top, title: title.to_owned(), detail, name, tags, keywords, root }
    }

    fn action(&self) -> Act {
        // The editor sits at the top. A previous visit may have scrolled
        // down to the calendar, beyond the last tile.
        if self.root && self.page != Page::Home {
            Act::Open(What::Settings(self.page))
        } else {
            Act::SettingAt(self.page, self.top)
        }
    }
}

pub(super) fn draw(ui: &mut Ui, mut head: Rect, mut a: Rect) {
    let st = ui.st;
    let back = st.settings.last.unwrap_or(Page::General);
    ui.icon_button(head.cut_left(36.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Settings(back)));
    head.cut_right(6.0);
    let query = st.draft(Field::Find);
    ui.field(head.center(head.w, 36.0), Field::Find, tr("Find a setting"), Some(g::SEARCH), 13.5);
    let mut index = st.settings.index.borrow_mut();
    if index.width != a.w || index.entries.is_empty() {
        *index = Index::build(ui, a.w);
    }
    index.filter(query);
    let count = index.matches.len();
    let mut caption = a.cut_top(30.0).inset(5.0, 0.0);
    let count_label = format!("{} / {}", (st.settings.selected + 1).min(count), count);
    ui.right(&count_label, caption.cut_right(74.0), 12.0, 600, ui.c.dim);
    ui.text(if query.trim().is_empty() { tr("Settings") } else { tr("Matching settings") }, caption, 12.0, 600, ui.c.dim);
    if count == 0 {
        ui.empty(a, g::SEARCH, tr("Nothing found"), query);
    } else {
        a.w += 10.0;
        ui.out.body = Some((a, count as f32 * ROW));
    }
}

pub(super) fn body(ui: &mut Ui, pixels_only: bool) {
    let st = ui.st;
    let index = st.settings.index.borrow();
    let mut area = ui.p.area();
    area.w -= 10.0;
    for (n, &i) in index.matches.iter().enumerate() {
        let entry = &index.entries[i];
        let r = area.cut_top(ROW).inset(1.0, 2.0);
        if pixels_only && !ui.p.sees(r) {
            continue;
        }
        let selected = st.settings.selected == n;
        if selected {
            ui.out.ring = Some((r, 10.0));
        }
        let clipped = ui.p.measure(&entry.title, 13.0, 600) > r.w - 80.0;
        let spot = ui.spot(r, &entry.title, 10.0, entry.action());
        if clipped {
            spot.tip = Some(entry.title.clone());
        }
        spot.detail = entry.detail.clone();
        spot.role = Role::Radio(selected);
        if !ui.p.sees(r) {
            continue;
        }
        let mut q = r.inset(12.0, 0.0);
        ui.p.fill(r, 10.0, ui.c.card);
        ui.p.icon(page(entry.page).0, q.cut_left(26.0), 16.0, ui.c.dim);
        ui.p.icon(g::RIGHT, q.cut_right(16.0), 11.0, ui.c.faint);
        q.cut_left(5.0);
        q.cut_right(6.0);
        ui.text(&entry.title, rect(q.x, q.y + 4.0, q.w, 21.0), 13.0, 600, ui.c.text);
        ui.text(&entry.detail, rect(q.x, q.y + 25.0, q.w, 18.0), 11.5, 400, ui.c.dim);
    }
}
