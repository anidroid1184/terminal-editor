//! Cuadrícula de celdas donde se dibuja la interfaz, y teclas de entrada.
use unicode_width::UnicodeWidthChar;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDER: u8 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    /// '\0' marca la segunda mitad de un carácter ancho.
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
    pub at: u8,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Rect {
    pub fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Rect { x, y, w, h }
    }
    pub fn has(&self, x: usize, y: usize) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Default)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Cell>,
}

pub fn cw(c: char) -> usize {
    if c.is_ascii() {
        return 1;
    }
    c.width().unwrap_or(0)
}
pub fn sw(s: &str) -> usize {
    s.chars().map(cw).sum()
}
/// Recorta un texto a `w` columnas, con puntos suspensivos si no cabe.
pub fn clip(s: &str, w: usize) -> String {
    if sw(s) <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        if n + cw(c) + 1 > w {
            break;
        }
        n += cw(c);
        out.push(c);
    }
    if w > 0 {
        out.push('…');
    }
    out
}

impl Grid {
    pub fn resize(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.cells.clear();
        self.cells.resize(w * h, Cell { ch: ' ', fg: 0, bg: 0, at: 0 });
    }
    pub fn set(&mut self, x: usize, y: usize, c: Cell) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = c;
        }
    }
    pub fn at(&mut self, x: usize, y: usize) -> Option<&mut Cell> {
        if x < self.w && y < self.h {
            Some(&mut self.cells[y * self.w + x])
        } else {
            None
        }
    }
    pub fn fill(&mut self, r: Rect, fg: u32, bg: u32) {
        for y in r.y..(r.y + r.h).min(self.h) {
            for x in r.x..(r.x + r.w).min(self.w) {
                self.cells[y * self.w + x] = Cell { ch: ' ', fg, bg, at: 0 };
            }
        }
    }
    /// Escribe texto sin pasar de la columna `max`. Devuelve la columna final.
    pub fn put(&mut self, x: usize, y: usize, max: usize, s: &str, fg: u32, bg: u32, at: u8) -> usize {
        let mut x = x;
        for ch in s.chars() {
            let w = cw(ch);
            if w == 0 || ch.is_control() {
                continue;
            }
            if x + w > max.min(self.w) {
                break;
            }
            self.set(x, y, Cell { ch, fg, bg, at });
            if w == 2 {
                self.set(x + 1, y, Cell { ch: '\0', fg, bg, at });
            }
            x += w;
        }
        x
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        for y in 0..self.h {
            let row: String = self.cells[y * self.w..(y + 1) * self.w].iter().map(|c| c.ch).filter(|c| *c != '\0').collect();
            s.push_str(row.trim_end());
            s.push('\n');
        }
        s
    }
}

pub const SHIFT: u8 = 1;
pub const ALT: u8 = 2;
pub const CTRL: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum K {
    Char(char),
    Enter,
    Tab,
    Esc,
    Back,
    Del,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PgUp,
    PgDn,
    F(u8),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Key {
    pub k: K,
    pub m: u8,
}
impl Key {
    pub fn new(k: K, m: u8) -> Key {
        // Las terminales no se ponen de acuerdo en mayúsculas ni en AltGr.
        match k {
            K::Char(c) if m & (CTRL | ALT) == (CTRL | ALT) && !c.is_ascii_alphanumeric() => Key { k, m: 0 },
            K::Char(c) if m & (CTRL | ALT) != 0 => {
                let up = c.is_uppercase();
                Key { k: K::Char(c.to_ascii_lowercase()), m: if up { m | SHIFT } else { m } }
            }
            K::Char(_) => Key { k, m: 0 },
            _ => Key { k, m },
        }
    }
    /// Lee atajos escritos como "ctrl+shift+k", "f5" o "alt+up".
    pub fn parse(s: &str) -> Option<Key> {
        let mut m = 0;
        let low = s.trim().to_lowercase();
        let mut k = None;
        for p in low.split('+') {
            match p {
                "ctrl" | "cmd" => m |= CTRL,
                "alt" => m |= ALT,
                "shift" => m |= SHIFT,
                "enter" => k = Some(K::Enter),
                "tab" => k = Some(K::Tab),
                "esc" | "escape" => k = Some(K::Esc),
                "up" => k = Some(K::Up),
                "down" => k = Some(K::Down),
                "left" => k = Some(K::Left),
                "right" => k = Some(K::Right),
                "home" => k = Some(K::Home),
                "end" => k = Some(K::End),
                "delete" => k = Some(K::Del),
                "backspace" => k = Some(K::Back),
                "pageup" => k = Some(K::PgUp),
                "pagedown" => k = Some(K::PgDn),
                _ if p.chars().count() == 1 => k = p.chars().next().map(K::Char),
                _ if p.starts_with('f') => k = p[1..].parse().ok().map(K::F),
                _ => return None,
            }
        }
        k.map(|k| Key { k, m })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mouse {
    Down,
    Drag,
    Up,
    Wheel(i32),
}
#[derive(Clone, Debug)]
pub enum Ev {
    Key(Key),
    Mouse(Mouse, usize, usize),
    Paste(String),
    Resize(usize, usize),
    Focus,
}
