//! Un archivo abierto: texto, cursor, selección y deshacer.
use crate::lang::{self, Lang};
use std::path::PathBuf;
use std::rc::Rc;

pub const TAB: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub l: usize,
    /// Posición en bytes dentro de la línea, siempre en límite de carácter.
    pub c: usize,
}
struct Edit {
    at: Pos,
    end: Pos,
    removed: String,
    inserted: String,
    before: Pos,
    id: u64,
    typing: bool,
    /// Se deshace junto con el anterior.
    chain: bool,
}
pub struct Doc {
    pub path: Option<PathBuf>,
    pub lines: Vec<String>,
    pub crlf: bool,
    pub bom: bool,
    pub cur: Pos,
    pub anchor: Option<Pos>,
    pub want: Option<usize>,
    pub top: usize,
    pub left: usize,
    pub lang: Rc<Lang>,
    pub indent: String,
    pub mtime: Option<u64>,
    /// La próxima vez que se dibuje, mover la vista hasta el cursor.
    pub follow: bool,
    /// Sube con cada cambio del texto: dice si alguien ya lo vio.
    pub stamp: u64,
    states: Vec<u32>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    next: u64,
    saved: u64,
    chain: Option<bool>,
}

/// Números que nunca se repiten, ni siquiera entre documentos.
fn stamp() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Doc {
    pub fn new(path: Option<PathBuf>, text: &str) -> Doc {
        let bom = text.starts_with('\u{feff}');
        let text = text.trim_start_matches('\u{feff}');
        // Solo se tratan como CRLF los archivos donde todas las líneas lo son.
        let nl = text.matches('\n').count();
        let crlf = nl > 0 && text.matches("\r\n").count() == nl;
        let lines: Vec<String> = if crlf {
            text.split("\r\n").map(String::from).collect()
        } else {
            text.split('\n').map(String::from).collect()
        };
        let lang = lang::for_file(path.as_deref(), lines.first().map(|s| s.as_str()).unwrap_or(""));
        let indent = guess_indent(&lines, &lang);
        Doc {
            path, lines, crlf, bom, lang, indent,
            cur: Pos::default(), anchor: None, want: None, top: 0, left: 0, mtime: None, follow: true, stamp: stamp(),
            states: vec![0], undo: vec![], redo: vec![], next: 1, saved: 0, chain: None,
        }
    }
    pub fn name(&self) -> String {
        match &self.path {
            Some(p) => p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
            None => "sin título".into(),
        }
    }
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    pub fn bytes(&self) -> Vec<u8> {
        let t = self.lines.join(if self.crlf { "\r\n" } else { "\n" });
        if self.bom { format!("\u{feff}{t}").into_bytes() } else { t.into_bytes() }
    }
    fn rev(&self) -> u64 {
        self.undo.last().map(|e| e.id).unwrap_or(0)
    }
    pub fn dirty(&self) -> bool {
        self.rev() != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.rev();
    }
    pub fn refresh_lang(&mut self) {
        self.lang = lang::for_file(self.path.as_deref(), &self.lines[0]);
        self.states.truncate(1);
    }
    pub fn end(&self) -> Pos {
        let l = self.lines.len() - 1;
        Pos { l, c: self.lines[l].len() }
    }
    pub fn clamp(&self, p: Pos) -> Pos {
        let l = p.l.min(self.lines.len() - 1);
        let s = &self.lines[l];
        let mut c = p.c.min(s.len());
        while !s.is_char_boundary(c) {
            c -= 1;
        }
        Pos { l, c }
    }

    // ---- edición ----
    pub fn slice(&self, a: Pos, b: Pos) -> String {
        if a.l == b.l {
            return self.lines[a.l][a.c..b.c].to_string();
        }
        let mut s = self.lines[a.l][a.c..].to_string();
        for l in a.l + 1..b.l {
            s.push('\n');
            s.push_str(&self.lines[l]);
        }
        s.push('\n');
        s.push_str(&self.lines[b.l][..b.c]);
        s
    }
    fn raw(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        self.states.truncate(a.l + 1);
        self.stamp = stamp();
        if a.l == b.l && !text.contains('\n') {
            self.lines[a.l].replace_range(a.c..b.c, text);
            return Pos { l: a.l, c: a.c + text.len() };
        }
        let suffix = self.lines[b.l][b.c..].to_string();
        let mut new: Vec<String> = text.split('\n').map(String::from).collect();
        new[0].insert_str(0, &self.lines[a.l][..a.c]);
        let last = new.len() - 1;
        let end = Pos { l: a.l + last, c: new[last].len() };
        new[last].push_str(&suffix);
        self.lines.splice(a.l..=b.l, new);
        end
    }
    /// Única puerta para cambiar el texto; así deshacer siempre cuadra.
    pub fn replace(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        self.edit(a, b, text, false)
    }
    fn edit(&mut self, a: Pos, b: Pos, text: &str, typing: bool) -> Pos {
        let removed = self.slice(a, b);
        if removed.is_empty() && text.is_empty() {
            return a;
        }
        let before = self.cur;
        let end = self.raw(a, b, text);
        self.redo.clear();
        self.cur = end;
        self.anchor = None;
        self.want = None;
        self.follow = true;
        let rev = self.rev();
        if typing && removed.is_empty() && rev != self.saved && self.chain.is_none() {
            if let Some(e) = self.undo.last_mut() {
                let boundary = text.starts_with(char::is_whitespace) && !e.inserted.ends_with(char::is_whitespace);
                if e.typing && e.end == a && !boundary {
                    e.inserted.push_str(text);
                    e.end = end;
                    return end;
                }
            }
        }
        let id = self.next;
        self.next += 1;
        let chain = match self.chain.as_mut() {
            Some(started) => std::mem::replace(started, true),
            None => false,
        };
        self.undo.push(Edit { at: a, end, removed, inserted: text.into(), before, id, typing, chain });
        end
    }
    /// Agrupa varios cambios en un solo paso de deshacer.
    pub fn group<R>(&mut self, f: impl FnOnce(&mut Doc) -> R) -> R {
        let outer = self.chain.is_some();
        if !outer {
            self.chain = Some(false);
        }
        let r = f(self);
        if !outer {
            self.chain = None;
        }
        r
    }
    pub fn undo(&mut self) -> bool {
        let mut any = false;
        while let Some(e) = self.undo.pop() {
            self.raw(e.at, e.end, &e.removed);
            self.cur = e.before;
            let chain = e.chain;
            self.redo.push(e);
            any = true;
            if !chain {
                break;
            }
        }
        self.after_jump();
        any
    }
    pub fn redo(&mut self) -> bool {
        let mut any = false;
        while let Some(e) = self.redo.pop() {
            let b = end_of(e.at, &e.removed);
            self.cur = self.raw(e.at, b, &e.inserted);
            self.undo.push(e);
            any = true;
            if !self.redo.last().map(|n| n.chain).unwrap_or(false) {
                break;
            }
        }
        self.after_jump();
        any
    }
    fn after_jump(&mut self) {
        self.anchor = None;
        self.want = None;
        self.follow = true;
        self.cur = self.clamp(self.cur);
    }
    pub fn sel(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        if a == self.cur {
            return None;
        }
        Some((a.min(self.cur), a.max(self.cur)))
    }
    pub fn sel_text(&self) -> String {
        self.sel().map(|(a, b)| self.slice(a, b)).unwrap_or_default()
    }
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.sel().unwrap_or((self.cur, self.cur));
        self.edit(a, b, s, false);
    }
    pub fn type_char(&mut self, c: char) {
        let next = self.lines[self.cur.l][self.cur.c..].chars().next();
        let prev = self.lines[self.cur.l][..self.cur.c].chars().next_back();
        let close = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' | '\'' | '`' => Some(c),
            _ => None,
        };
        if let Some((a, b)) = self.sel() {
            if let Some(q) = close {
                // Rodear la selección en vez de borrarla.
                let t = self.slice(a, b);
                self.edit(a, b, &format!("{c}{t}{q}"), false);
                return;
            }
        } else {
            if next == Some(c) && matches!(c, ')' | ']' | '}' | '"' | '\'' | '`') {
                self.cur.c += c.len_utf8();
                self.want = None;
                return;
            }
            let quote = matches!(c, '"' | '\'' | '`');
            let room = next.map(|n| n.is_whitespace() || ")]},;".contains(n)).unwrap_or(true);
            if let Some(q) = close {
                if room && !(quote && prev.map(|p| is_word(p) || p == c || p == '&' || p == '<').unwrap_or(false)) {
                    let p = self.cur;
                    self.group(|d| d.edit(p, p, &format!("{c}{q}"), false));
                    self.cur.c -= q.len_utf8();
                    return;
                }
            }
            if c == '}' && self.lines[self.cur.l][..self.cur.c].trim().is_empty() && self.cur.c > 0 {
                let ind = &self.lines[self.cur.l][..self.cur.c];
                let keep = ind.strip_suffix(self.indent.as_str()).unwrap_or(ind).to_string();
                let a = Pos { l: self.cur.l, c: 0 };
                self.edit(a, self.cur, &format!("{keep}}}"), false);
                return;
            }
        }
        let (a, b) = self.sel().unwrap_or((self.cur, self.cur));
        let mut buf = [0; 4];
        self.edit(a, b, c.encode_utf8(&mut buf), true);
    }
    pub fn newline(&mut self) {
        let (a, b) = self.sel().unwrap_or((self.cur, self.cur));
        let line = &self.lines[a.l];
        let n = (line.len() - line.trim_start().len()).min(a.c);
        let ind = line[..n].to_string();
        let prev = line[..a.c].trim_end().chars().next_back();
        let next = self.lines[b.l][b.c..].chars().next();
        let opens = matches!(prev, Some('{') | Some('[') | Some('('))
            || (prev == Some(':') && matches!(self.lang.id.as_str(), "python" | "yaml"));
        if opens && matches!(next, Some('}') | Some(']') | Some(')')) {
            let one = format!("\n{ind}{}", self.indent);
            self.edit(a, b, &format!("{one}\n{ind}"), false);
            self.cur = Pos { l: a.l + 1, c: one.len() - 1 };
        } else {
            let extra = if opens { self.indent.clone() } else { String::new() };
            self.edit(a, b, &format!("\n{ind}{extra}"), false);
        }
    }
    pub fn backspace(&mut self, word: bool) {
        if let Some((a, b)) = self.sel() {
            self.edit(a, b, "", false);
            return;
        }
        let p = self.cur;
        let before = &self.lines[p.l][..p.c];
        let (prev, next) = (before.chars().next_back(), self.lines[p.l][p.c..].chars().next());
        let pair = matches!((prev, next), (Some('('), Some(')')) | (Some('['), Some(']')) | (Some('{'), Some('}')) | (Some('"'), Some('"')) | (Some('\''), Some('\'')) | (Some('`'), Some('`')));
        let mut a = if word { self.word_left(p) } else { self.left_of(p) };
        let mut b = p;
        if pair && !word {
            b.c += 1;
        } else if !word && p.c > 0 && before.chars().all(|c| c == ' ') && self.indent.starts_with(' ') {
            let u = self.indent.len();
            a.c = (p.c - 1) / u * u;
        }
        self.edit(a, b, "", false);
    }
    pub fn delete(&mut self, word: bool) {
        let (a, b) = self.sel().unwrap_or_else(|| (self.cur, if word { self.word_right(self.cur) } else { self.right_of(self.cur) }));
        self.edit(a, b, "", false);
    }
    /// Líneas que toca la selección.
    pub fn sel_lines(&self) -> (usize, usize) {
        match self.sel() {
            Some((a, b)) => (a.l, if b.c == 0 && b.l > a.l { b.l - 1 } else { b.l }),
            None => (self.cur.l, self.cur.l),
        }
    }
    /// Cambia líneas completas y deja seleccionadas las mismas.
    fn map_lines(&mut self, f: impl Fn(&str) -> String) {
        let (a, b) = self.sel_lines();
        let had = self.sel().is_some();
        let old_c = self.cur.c;
        let old_len = self.lines[self.cur.l].len();
        let cl = self.cur.l;
        let new: Vec<String> = self.lines[a..=b].iter().map(|l| f(l)).collect();
        let e = self.edit(Pos { l: a, c: 0 }, Pos { l: b, c: self.lines[b].len() }, &new.join("\n"), false);
        if had {
            self.anchor = Some(Pos { l: a, c: 0 });
            self.cur = e;
        } else {
            let c = (old_c + self.lines[cl].len()).saturating_sub(old_len);
            self.cur = self.clamp(Pos { l: cl, c });
        }
    }
    pub fn indent_lines(&mut self, back: bool) {
        let u = self.indent.clone();
        self.map_lines(|l| {
            if !back {
                return if l.is_empty() { String::new() } else { format!("{u}{l}") };
            }
            if let Some(r) = l.strip_prefix('\t') {
                return r.into();
            }
            let n = l.bytes().take_while(|b| *b == b' ').count().min(u.len().max(1));
            l[n..].into()
        });
    }
    pub fn tab(&mut self) {
        if self.sel().map(|(a, b)| a.l != b.l).unwrap_or(false) {
            self.indent_lines(false);
        } else if self.indent == "\t" {
            self.insert("\t");
        } else {
            let u = self.indent.len();
            let col = self.vcol(self.cur);
            self.insert(&" ".repeat(u - col % u));
        }
    }
    pub fn toggle_comment(&mut self) {
        let (open, close) = match (self.lang.line.first(), &self.lang.block) {
            (Some(l), _) => (l.clone(), String::new()),
            (None, Some((a, b))) => (a.clone(), b.clone()),
            _ => return,
        };
        let (a, b) = self.sel_lines();
        let used: Vec<&String> = self.lines[a..=b].iter().filter(|l| !l.trim().is_empty()).collect();
        let on = !used.is_empty() && used.iter().all(|l| l.trim_start().starts_with(&open));
        let col = used.iter().map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
        self.map_lines(|l| {
            if l.trim().is_empty() {
                return l.into();
            }
            if on {
                let n = l.len() - l.trim_start().len();
                let r = l[n..].strip_prefix(&open).unwrap_or(&l[n..]);
                let mut r = r.strip_prefix(' ').unwrap_or(r).to_string();
                if !close.is_empty() {
                    if let Some(x) = r.trim_end().strip_suffix(&close) {
                        r = x.strip_suffix(' ').unwrap_or(x).to_string();
                    }
                }
                format!("{}{}", &l[..n], r)
            } else {
                // `col` cae en sangría común, pero puede mezclar tabuladores.
                let n = if l.is_char_boundary(col) { col } else { 0 };
                let tail = if close.is_empty() { String::new() } else { format!(" {close}") };
                format!("{}{open} {}{tail}", &l[..n], &l[n..])
            }
        });
    }
    pub fn move_lines(&mut self, down: bool) {
        let (a, b) = self.sel_lines();
        if (down && b + 1 >= self.lines.len()) || (!down && a == 0) {
            return;
        }
        let (cur, anchor) = (self.cur, self.anchor);
        let (x, y) = if down { (a, b + 1) } else { (a - 1, b) };
        let mut ls: Vec<String> = self.lines[x..=y].to_vec();
        if down { ls.rotate_right(1) } else { ls.rotate_left(1) }
        self.edit(Pos { l: x, c: 0 }, Pos { l: y, c: self.lines[y].len() }, &ls.join("\n"), false);
        let mv = |p: Pos| Pos { l: if down { p.l + 1 } else { p.l - 1 }, c: p.c };
        self.cur = self.clamp(mv(cur));
        self.anchor = anchor.filter(|p| down || p.l > 0).map(|p| self.clamp(mv(p)));
    }
    pub fn dup_lines(&mut self) {
        let (a, b) = self.sel_lines();
        let t = self.lines[a..=b].join("\n");
        let cur = self.cur;
        let e = Pos { l: b, c: self.lines[b].len() };
        self.edit(e, e, &format!("\n{t}"), false);
        self.cur = Pos { l: cur.l + b - a + 1, c: cur.c };
    }
    pub fn delete_lines(&mut self) {
        let (a, b) = self.sel_lines();
        let (s, e) = if b + 1 < self.lines.len() {
            (Pos { l: a, c: 0 }, Pos { l: b + 1, c: 0 })
        } else if a > 0 {
            (Pos { l: a - 1, c: self.lines[a - 1].len() }, self.end())
        } else {
            (Pos::default(), self.end())
        };
        let c = self.cur.c;
        self.edit(s, e, "", false);
        self.cur = self.clamp(Pos { l: a.min(self.lines.len() - 1), c });
    }

    // ---- movimiento ----
    pub fn left_of(&self, p: Pos) -> Pos {
        match self.lines[p.l][..p.c].chars().next_back() {
            Some(c) => Pos { l: p.l, c: p.c - c.len_utf8() },
            None if p.l > 0 => Pos { l: p.l - 1, c: self.lines[p.l - 1].len() },
            None => p,
        }
    }
    pub fn right_of(&self, p: Pos) -> Pos {
        match self.lines[p.l][p.c..].chars().next() {
            Some(c) => Pos { l: p.l, c: p.c + c.len_utf8() },
            None if p.l + 1 < self.lines.len() => Pos { l: p.l + 1, c: 0 },
            None => p,
        }
    }
    pub fn word_left(&self, p: Pos) -> Pos {
        if p.c == 0 {
            return self.left_of(p);
        }
        let s = &self.lines[p.l][..p.c];
        let t = s.trim_end();
        let Some(last) = t.chars().next_back() else { return Pos { l: p.l, c: 0 } };
        let w = is_word(last);
        let c = t.trim_end_matches(|c: char| is_word(c) == w && !c.is_whitespace()).len();
        Pos { l: p.l, c }
    }
    pub fn word_right(&self, p: Pos) -> Pos {
        let s = &self.lines[p.l][p.c..];
        if s.is_empty() {
            return self.right_of(p);
        }
        let t = s.trim_start();
        let Some(first) = t.chars().next() else { return Pos { l: p.l, c: self.lines[p.l].len() } };
        let w = is_word(first);
        let r = t.trim_start_matches(|c: char| is_word(c) == w && !c.is_whitespace());
        Pos { l: p.l, c: self.lines[p.l].len() - r.len() }
    }
    pub fn go(&mut self, p: Pos, select: bool) {
        if select {
            self.anchor.get_or_insert(self.cur);
        } else {
            self.anchor = None;
        }
        self.cur = self.clamp(p);
        self.want = None;
        self.follow = true;
    }
    pub fn vertical(&mut self, d: isize, select: bool) {
        let want = self.want.unwrap_or_else(|| self.vcol(self.cur));
        let l = self.cur.l as isize + d;
        let p = if l < 0 {
            Pos::default()
        } else if l as usize >= self.lines.len() {
            self.end()
        } else {
            self.at_vcol(l as usize, want)
        };
        self.go(p, select);
        self.want = Some(want);
    }
    pub fn home(&mut self, select: bool) {
        let s = &self.lines[self.cur.l];
        let n = s.len() - s.trim_start().len();
        let c = if self.cur.c == n { 0 } else { n };
        self.go(Pos { l: self.cur.l, c }, select);
    }
    pub fn select_word(&mut self, p: Pos) {
        let s = &self.lines[p.l];
        let a = s[..p.c].trim_end_matches(is_word).len();
        let b = s.len() - s[p.c..].trim_start_matches(is_word).len();
        self.anchor = Some(Pos { l: p.l, c: a });
        self.cur = Pos { l: p.l, c: b };
    }
    /// Columna en pantalla de una posición, contando tabuladores y anchos.
    pub fn vcol(&self, p: Pos) -> usize {
        let mut v = 0;
        for c in self.lines[p.l][..p.c].chars() {
            v += adv(c, v);
        }
        v
    }
    pub fn at_vcol(&self, l: usize, want: usize) -> Pos {
        let mut v = 0;
        for (i, c) in self.lines[l].char_indices() {
            let w = adv(c, v);
            if v + w > want {
                return Pos { l, c: i };
            }
            v += w;
        }
        Pos { l, c: self.lines[l].len() }
    }
    /// Estado del coloreado al empezar la línea `l`.
    pub fn state_at(&mut self, l: usize) -> u32 {
        while self.states.len() <= l {
            let i = self.states.len() - 1;
            let s = lang::line(&self.lang, &self.lines[i], self.states[i]).1;
            self.states.push(s);
        }
        self.states[l]
    }
    pub fn find(&self, q: &str, from: Pos, back: bool) -> Option<(Pos, Pos)> {
        if q.is_empty() {
            return None;
        }
        let n = self.lines.len();
        for i in 0..=n {
            let l = if back { (from.l + n * 2 - i) % n } else { (from.l + i) % n };
            let ms = matches(&self.lines[l], q);
            let pick = if back {
                ms.iter().rev().find(|m| if i == 0 { m.0 < from.c } else { true })
            } else {
                ms.iter().find(|m| if i == 0 { m.0 >= from.c } else { true })
            };
            if let Some(m) = pick {
                return Some((Pos { l, c: m.0 }, Pos { l, c: m.1 }));
            }
        }
        None
    }
    pub fn replace_all(&mut self, q: &str, to: &str) -> usize {
        let mut n = 0;
        let mut out = Vec::with_capacity(self.lines.len());
        for l in &self.lines {
            let mut s = String::new();
            let mut last = 0;
            for (a, b) in matches(l, q) {
                s.push_str(&l[last..a]);
                s.push_str(to);
                last = b;
                n += 1;
            }
            s.push_str(&l[last..]);
            out.push(s);
        }
        if n > 0 {
            let cur = self.cur;
            self.edit(Pos::default(), self.end(), &out.join("\n"), false);
            self.cur = self.clamp(cur);
        }
        n
    }
    /// Paréntesis o llave que hace pareja con la que está junto al cursor.
    pub fn bracket(&self) -> Option<(Pos, Pos)> {
        let s = &self.lines[self.cur.l];
        let at = |c: usize| s[c..].chars().next();
        let mut p = self.cur;
        let ok = |c: Option<char>| c.map(|c| "()[]{}".contains(c)).unwrap_or(false);
        if !ok(at(p.c)) {
            if p.c == 0 || !ok(s[..p.c].chars().next_back()) {
                return None;
            }
            p.c -= 1;
        }
        let c = at(p.c)?;
        let i = "()[]{}".find(c)?;
        let fwd = i % 2 == 0;
        let other = "()[]{}".as_bytes()[i ^ 1] as char;
        let mut depth = 0;
        let mut l = p.l;
        for _ in 0..2000 {
            let line = &self.lines[l];
            if line.len() > 20_000 {
                return None;
            }
            let mut it: Vec<(usize, char)> = line.char_indices().filter(|(j, _)| l != p.l || if fwd { *j >= p.c } else { *j <= p.c }).collect();
            if !fwd {
                it.reverse();
            }
            for (j, ch) in it {
                if ch == c {
                    depth += 1;
                } else if ch == other {
                    depth -= 1;
                    if depth == 0 {
                        return Some((p, Pos { l, c: j }));
                    }
                }
            }
            if fwd {
                l += 1;
                if l >= self.lines.len() {
                    return None;
                }
            } else {
                l = l.checked_sub(1)?;
            }
        }
        None
    }
}
fn end_of(a: Pos, s: &str) -> Pos {
    match s.rfind('\n') {
        None => Pos { l: a.l, c: a.c + s.len() },
        Some(i) => Pos { l: a.l + s.matches('\n').count(), c: s.len() - i - 1 },
    }
}
pub fn adv(c: char, v: usize) -> usize {
    if c == '\t' { TAB - v % TAB } else if c.is_control() { 1 } else { crate::grid::cw(c) }
}
/// Coincidencias en una línea. Sin mayúsculas en la búsqueda, las ignora.
pub fn matches(line: &str, q: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    if q.is_empty() {
        return out;
    }
    if q.chars().any(char::is_uppercase) {
        out.extend(line.match_indices(q).map(|(i, m)| (i, i + m.len())));
        return out;
    }
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut i = 0;
    while i < line.len() {
        let mut it = line[i..].char_indices();
        let mut end = 0;
        let ok = q.chars().all(|qc| match it.next() {
            Some((j, c)) if low(c) == qc => {
                end = i + j + c.len_utf8();
                true
            }
            _ => false,
        });
        if ok {
            out.push((i, end));
            i = end;
        } else {
            i += line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        }
    }
    out
}
fn guess_indent(lines: &[String], lang: &Lang) -> String {
    for l in lines.iter().take(2000) {
        if l.starts_with('\t') {
            return "\t".into();
        }
        let n = l.bytes().take_while(|b| *b == b' ').count();
        if (n == 2 || n == 4 || n == 8) && l.len() > n && !l[n..].starts_with('*') {
            return " ".repeat(n);
        }
    }
    match lang.id.as_str() {
        "go" | "makefile" => "\t".into(),
        "javascript" | "typescript" | "html" | "css" | "json" | "yaml" | "vue" => "  ".into(),
        _ => "    ".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> Doc {
        Doc::new(None, s)
    }
    #[test]
    fn deshacer_y_rehacer_vuelven_al_mismo_texto() {
        let mut x = d("uno\ndos\ntres");
        let states = ["uno\ndos\ntres"];
        x.go(Pos { l: 1, c: 3 }, false);
        x.newline();
        for c in "ñandú (".chars() {
            x.type_char(c);
        }
        x.move_lines(false);
        x.dup_lines();
        x.group(|x| {
            x.insert("a\nb\nc");
            x.insert("z");
        });
        x.delete_lines();
        x.replace_all("a", "AA");
        let fin = x.text();
        let mut n = 0;
        while x.undo() {
            n += 1;
        }
        assert!(n > 4);
        assert_eq!(x.text(), states[0]);
        assert!(!x.dirty());
        while x.redo() {}
        assert_eq!(x.text(), fin);
    }
    #[test]
    fn conserva_fin_de_linea_y_salto_final() {
        for s in ["a\r\nb\r\n", "a\nb\n", "a\r\nb\n", "\u{feff}a\n", ""] {
            assert_eq!(d(s).bytes(), s.as_bytes());
        }
    }
    #[test]
    fn pares_y_sangria() {
        let mut x = Doc::new(Some("a.rs".into()), "");
        for c in "fn a() {".chars() {
            x.type_char(c);
        }
        x.newline();
        x.type_char('x');
        assert_eq!(x.text(), "fn a() {\n    x\n}");
    }
    #[test]
    fn guardar_en_medio_de_la_escritura() {
        let mut x = d("");
        x.type_char('a');
        x.mark_saved();
        x.type_char('b');
        assert!(x.dirty());
        x.undo();
        assert_eq!(x.text(), "a");
        assert!(!x.dirty());
    }
    #[test]
    fn buscar_sin_mayusculas_con_acentos() {
        assert_eq!(matches("Él y él", "él").len(), 2);
        let x = d("ab\nab");
        assert_eq!(x.find("ab", Pos { l: 1, c: 1 }, false).unwrap().0, Pos { l: 0, c: 0 });
        assert_eq!(x.find("ab", Pos { l: 0, c: 0 }, true).unwrap().0, Pos { l: 1, c: 0 });
    }
    #[test]
    fn comentar_ida_y_vuelta() {
        let mut x = Doc::new(Some("a.py".into()), "def a():\n    b\n\n    c");
        x.go(Pos::default(), false);
        x.go(x.end(), true);
        x.toggle_comment();
        assert_eq!(x.lines[1], "#     b");
        x.toggle_comment();
        assert_eq!(x.text(), "def a():\n    b\n\n    c");
    }
}
