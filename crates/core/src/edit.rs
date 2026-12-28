//! A single-line text field without the drawing. Positions count characters, not bytes.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBox {
    pub text: String,
    pub caret: usize,
    /// The other end of the selection.
    pub anchor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

impl TextBox {
    pub fn new(text: &str) -> Self {
        let n = text.chars().count();
        Self { text: text.into(), caret: n, anchor: n }
    }
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn set(&mut self, text: &str) {
        *self = Self::new(text);
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    fn byte(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        self.text.char_indices().nth(pos).map_or(self.text.len(), |(offset, _)| offset)
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.selection();
        self.text[self.byte(a)..self.byte(b)].to_owned()
    }
    /// The text before a position, for measuring.
    pub fn before(&self, at: usize) -> String {
        self.text[..self.byte(at)].to_owned()
    }
    fn replace(&mut self, a: usize, b: usize, with: &str) -> bool {
        let range = self.byte(a)..self.byte(b);
        let changed = &self.text[range.clone()] != with;
        if changed {
            self.text.replace_range(range, with);
        }
        self.caret = a + with.chars().count();
        self.anchor = self.caret;
        changed
    }
    pub fn insert(&mut self, s: &str) {
        self.insert_changed(s);
    }
    /// A large paste never needs an unbounded copy, even when it contains line breaks.
    pub fn insert_changed(&mut self, s: &str) -> bool {
        const MOST: usize = 2000;
        let len = self.len();
        let (a, b) = self.selection();
        let (a, b) = (a.min(len), b.min(len));
        let room = MOST.saturating_sub(len - (b - a));
        let s = s.trim_end_matches(['\r', '\n']);
        if s.len() <= room && !s.chars().any(char::is_control) {
            return self.replace(a, b, s);
        }
        let mut clean = String::with_capacity(room.min(s.len()));
        let mut chars = s.chars().peekable();
        for _ in 0..room {
            let Some(c) = chars.next() else { break };
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            clean.push(if c.is_control() { ' ' } else { c });
        }
        self.replace(a, b, &clean)
    }
    fn to(&self, m: Move) -> usize {
        let len = self.len();
        let mut i = self.caret.min(len);
        match m {
            Move::Left => i.saturating_sub(1),
            Move::Right => (i + 1).min(len),
            Move::Start => 0,
            Move::End => len,
            Move::WordLeft => {
                let mut chars = self.text[..self.byte(i)].chars().rev().peekable();
                while chars.next_if(|c| c.is_whitespace()).is_some() {
                    i -= 1;
                }
                while chars.next_if(|c| !c.is_whitespace()).is_some() {
                    i -= 1;
                }
                i
            }
            Move::WordRight => {
                let mut chars = self.text[self.byte(i)..].chars().peekable();
                while chars.next_if(|c| !c.is_whitespace()).is_some() {
                    i += 1;
                }
                while chars.next_if(|c| c.is_whitespace()).is_some() {
                    i += 1;
                }
                i
            }
        }
    }
    pub fn go(&mut self, m: Move, select: bool) {
        let (a, b) = self.selection();
        self.caret = match m {
            // Arrow keys drop a selection at its edge.
            Move::Left if !select && a != b => a,
            Move::Right if !select && a != b => b,
            _ => self.to(m),
        };
        if !select {
            self.anchor = self.caret;
        }
    }
    pub fn place(&mut self, at: usize, select: bool) {
        self.caret = at.min(self.len());
        if !select {
            self.anchor = self.caret;
        }
    }
    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.len());
    }
    /// Delete the selection, or what `m` jumps over.
    pub fn delete(&mut self, m: Move) {
        let len = self.len();
        let (a, b) = self.selection();
        let (a, b) = (a.min(len), b.min(len));
        if a != b {
            self.replace(a, b, "");
        } else {
            let t = self.to(m);
            self.replace(t.min(a), t.max(a), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_paste_replaces_a_unicode_selection_and_preserves_surrounding_text() {
        let mut t = TextBox::new("а🦀文z");
        t.place(1, false);
        t.place(3, true);
        assert!(!t.insert_changed("🦀文"));
        assert_eq!((t.caret, t.anchor), (3, 3));
        t.place(1, true);
        assert!(t.insert_changed("ż\r\n\t日\r"));
        assert_eq!(t.text, "аż  日z");
        t.place(1, false);
        assert!(t.insert_changed(&"🦀".repeat(100_000)));
        assert_eq!(t.len(), 2000);
        assert!(t.text.ends_with("ż  日z"));
        assert!(!t.insert_changed("more"));
        t.select_all();
        t.insert(&"a\r\n".repeat(120_000));
        assert_eq!(t.text, "a ".repeat(1000));
    }
    #[test]
    fn word_movement_uses_characters_in_both_directions() {
        let mut t = TextBox::new("кофе\u{2003}🧭  trzy");
        t.go(Move::WordLeft, false);
        assert_eq!(t.caret, 8);
        t.go(Move::WordLeft, true);
        assert_eq!(t.selected(), "🧭  ");
        t.go(Move::WordRight, false);
        assert_eq!(t.caret, 8);
        t.select_all();
        t.text.clear();
        t.insert("я");
        assert_eq!((t.text.as_str(), t.caret), ("я", 1));
    }
    #[test]
    fn typing_and_deleting_polish() {
        let mut t = TextBox::default();
        for s in ["ż", "ó", "ł", "w", "\n"] {
            t.insert(s);
        }
        assert_eq!((t.text.as_str(), t.caret), ("żółw", 4));
        t.delete(Move::Left);
        t.go(Move::Start, false);
        t.delete(Move::Right);
        assert_eq!((t.text.as_str(), t.caret), ("ół", 0));
    }
    #[test]
    fn selections() {
        let mut t = TextBox::new("one two three");
        t.go(Move::WordLeft, true);
        assert_eq!(t.selected(), "three");
        t.insert("3");
        assert_eq!(t.text, "one two 3");
        t.select_all();
        t.go(Move::Left, false);
        assert_eq!((t.caret, t.selected().as_str()), (0, ""));
        t.go(Move::WordRight, false);
        assert_eq!(t.caret, 4);
        t.delete(Move::WordRight);
        assert_eq!(t.text, "one 3");
        t.insert("a\r\nb");
        assert_eq!(t.text, "one a b3");
    }
}
