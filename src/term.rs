//! Terminal integrada: un shell de verdad dentro del panel.
use crate::grid::{Cell, Grid, Key, Rect, ALT, BOLD, CTRL, ITALIC, K, SHIFT, UNDER};
use crate::host::Shell;
use crate::theme::Theme;

const HISTORY: usize = 5000;

pub struct Term {
    pub id: usize,
    pub title: String,
    pub dead: bool,
    parser: vt100::Parser,
    shell: Box<dyn Shell>,
    size: (u16, u16),
    back: usize,
    /// Últimos bytes, por si una consulta llega partida en dos lecturas.
    tail: Vec<u8>,
}

impl Term {
    pub fn new(id: usize, shell: Box<dyn Shell>, cols: u16, rows: u16) -> Term {
        Term { id, title: format!("terminal {id}"), dead: false, parser: vt100::Parser::new(rows, cols, HISTORY), shell, size: (cols, rows), back: 0, tail: vec![] }
    }
    pub fn output(&mut self, b: &[u8]) {
        self.parser.process(b);
        // Algunos shells (fish, ConPTY) preguntan dónde está el cursor y esperan respuesta.
        let known = self.tail.len();
        let mut all = std::mem::take(&mut self.tail);
        all.extend_from_slice(b);
        let count = |q: &[u8]| all.windows(q.len()).enumerate().filter(|(i, w)| *w == q && i + q.len() > known).count();
        let (pos, da) = (count(b"\x1b[6n"), count(b"\x1b[c") + count(b"\x1b[0c"));
        for _ in 0..pos {
            let (r, c) = self.parser.screen().cursor_position();
            self.shell.write(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
        }
        for _ in 0..da {
            self.shell.write(b"\x1b[?6c");
        }
        self.tail = all[all.len().saturating_sub(3)..].to_vec();
    }
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        self.shell.cwd()
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let s = (cols.max(4) as u16, rows.max(2) as u16);
        if s != self.size {
            self.size = s;
            self.parser.screen_mut().set_size(s.1, s.0);
            self.shell.resize(s.0, s.1);
        }
    }
    pub fn send(&mut self, s: &str) {
        self.back = 0;
        self.shell.write(s.as_bytes());
    }
    pub fn paste(&mut self, s: &str) {
        let s = s.replace("\r\n", "\r").replace('\n', "\r");
        if self.parser.screen().bracketed_paste() {
            // Quitar el cierre evita que lo pegado se escape y se ejecute solo.
            let s = s.replace('\x1b', "");
            self.send(&format!("\x1b[200~{s}\x1b[201~"));
        } else {
            self.send(&s);
        }
    }
    pub fn scroll(&mut self, d: i32) {
        if self.parser.screen().alternate_screen() {
            let k = if d < 0 { "\x1b[A" } else { "\x1b[B" };
            self.shell.write(k.repeat(d.unsigned_abs() as usize).as_bytes());
            return;
        }
        self.back = (self.back as i32 - d).clamp(0, HISTORY as i32) as usize;
        self.parser.screen_mut().set_scrollback(self.back);
        self.back = self.parser.screen().scrollback();
    }
    pub fn key(&mut self, k: Key) {
        let app = self.parser.screen().application_cursor();
        let m = 1 + (k.m & SHIFT) + if k.m & ALT > 0 { 2 } else { 0 } + if k.m & CTRL > 0 { 4 } else { 0 };
        let arrow = |c: char| if m > 1 { format!("\x1b[1;{m}{c}") } else if app { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
        let tilde = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
        let alt = if k.m & ALT > 0 { "\x1b" } else { "" };
        let s = match k.k {
            K::Char(c) if k.m & CTRL > 0 => {
                let b = match c {
                    ' ' | '2' | '@' => 0,
                    'a'..='z' => c as u8 - b'a' + 1,
                    '[' | '3' => 27,
                    '\\' | '4' => 28,
                    ']' | '5' => 29,
                    '6' | '^' => 30,
                    '_' | '/' | '7' => 31,
                    _ => return,
                };
                format!("{alt}{}", b as char)
            }
            K::Char(c) => format!("{alt}{c}"),
            K::Enter => format!("{alt}\r"),
            K::Tab if k.m & SHIFT > 0 => "\x1b[Z".into(),
            K::Tab => "\t".into(),
            K::Esc => "\x1b".into(),
            K::Back if k.m & CTRL > 0 => "\x17".into(),
            K::Back => format!("{alt}\x7f"),
            K::Del => tilde(3),
            K::Up => arrow('A'),
            K::Down => arrow('B'),
            K::Right => arrow('C'),
            K::Left => arrow('D'),
            K::Home => arrow('H'),
            K::End => arrow('F'),
            K::PgUp => tilde(5),
            K::PgDn => tilde(6),
            K::F(n) => match n {
                1..=4 => format!("\x1bO{}", (b'P' + n - 1) as char),
                5 => tilde(15),
                6..=10 => tilde(n + 11),
                _ => tilde(n + 12),
            },
        };
        self.send(&s);
        self.parser.screen_mut().set_scrollback(0);
    }
    /// Dibuja la pantalla del shell. Devuelve dónde va el cursor.
    pub fn draw(&self, g: &mut Grid, r: Rect, t: &Theme) -> Option<(usize, usize)> {
        let s = self.parser.screen();
        let col = |c: vt100::Color, d: u32| match c {
            vt100::Color::Default => d,
            vt100::Color::Idx(i) => idx(i, t),
            vt100::Color::Rgb(a, b, c) => (a as u32) << 16 | (b as u32) << 8 | c as u32,
        };
        for y in 0..r.h {
            for x in 0..r.w {
                let Some(c) = s.cell(y as u16, x as u16) else { continue };
                let (mut fg, mut bg) = (col(c.fgcolor(), t.fg), col(c.bgcolor(), t.panel));
                if c.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                let ch = if c.is_wide_continuation() { '\0' } else { c.contents().chars().next().unwrap_or(' ') };
                let at = if c.bold() { BOLD } else { 0 } | if c.italic() { ITALIC } else { 0 } | if c.underline() { UNDER } else { 0 };
                g.set(r.x + x, r.y + y, Cell { ch, fg, bg, at });
            }
        }
        let (cy, cx) = s.cursor_position();
        (!s.hide_cursor() && self.back == 0 && !self.dead && (cy as usize) < r.h).then(|| (r.x + (cx as usize).min(r.w - 1), r.y + cy as usize))
    }
}
fn idx(i: u8, t: &Theme) -> u32 {
    match i {
        0..=15 => t.ansi[i as usize],
        16..=231 => {
            let n = i as u32 - 16;
            let f = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            f(n / 36) << 16 | f(n / 6 % 6) << 8 | f(n % 6)
        }
        _ => (8 + (i as u32 - 232) * 10) * 0x010101,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    struct S(Rc<RefCell<Vec<u8>>>);
    impl Shell for S {
        fn write(&mut self, b: &[u8]) {
            self.0.borrow_mut().extend_from_slice(b);
        }
        fn resize(&mut self, _: u16, _: u16) {}
    }
    #[test]
    fn responde_la_consulta_del_cursor_una_sola_vez() {
        let o = Rc::new(RefCell::new(vec![]));
        let mut t = Term::new(1, Box::new(S(o.clone())), 20, 5);
        t.output(b"hola\x1b[");
        t.output(b"6n");
        t.output(b"x");
        assert_eq!(o.borrow().as_slice(), b"\x1b[1;5R");
        o.borrow_mut().clear();
        t.key(Key::new(K::Char('c'), CTRL));
        t.key(Key::new(K::Up, 0));
        assert_eq!(o.borrow().as_slice(), b"\x03\x1b[A");
    }
}
