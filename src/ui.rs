//! Dibujo de la interfaz. Cada zona que se puede tocar queda en `hits`.
use crate::app::{App, Focus, Hit, Input, Mode, Overlay, COMMANDS};
use crate::doc::{adv, matches, Pos, TAB};
use crate::grid::{clip, sw, Cell, Grid, Rect, BOLD, ITALIC, UNDER};
use crate::host::Git;
use crate::icons::{self, Icon};
use crate::lang::{self, Tok};
use crate::theme::{mix, Theme};

pub struct Layout {
    pub side: Rect,
    pub tabs: Rect,
    pub editor: Rect,
    pub term: Rect,
    pub status: Rect,
}

impl App {
    pub fn layout(&self) -> Layout {
        let (w, h) = (self.grid.w, self.grid.h);
        let body = h.saturating_sub(1);
        let over = self.narrow();
        let sw = if !self.side { 0 } else if over { w.saturating_sub(5).min(36) } else { self.side_w.min(w * 2 / 3) };
        let x = if over { 0 } else { sw };
        let th = if self.term_open {
            let auto = if self.focus == Focus::Term && over { body / 2 } else { body / 3 };
            (if self.term_h > 0 { self.term_h } else { auto }).clamp(3, body.saturating_sub(5).max(3))
        } else {
            0
        };
        Layout {
            side: Rect::new(0, 0, sw, body),
            tabs: Rect::new(x, 0, w - x, 1),
            editor: Rect::new(x, 1, w - x, body.saturating_sub(1 + th)),
            term: Rect::new(x, body.saturating_sub(th), w - x, th),
            status: Rect::new(0, body, w, 1),
        }
    }
    fn gutter(&self) -> usize {
        let n = self.docs.get(self.tab).map(|d| d.lines.len()).unwrap_or(0);
        n.to_string().len().max(3) + if self.narrow() { 1 } else { 3 }
    }
    fn find_rows(&self) -> usize {
        self.find.as_ref().map(|f| 1 + f.replacing as usize).unwrap_or(0)
    }
    pub fn text_rect(&self) -> Rect {
        let e = self.layout().editor;
        let (g, f) = (self.gutter(), self.find_rows());
        Rect::new(e.x + g, e.y + f, e.w.saturating_sub(g + 1), e.h.saturating_sub(f))
    }
    fn icon(&self, i: Icon) -> String {
        if self.nerd { format!("{} ", i.glyph) } else { i.badge.to_string() }
    }

    pub fn draw(&mut self) {
        let mut g = std::mem::take(&mut self.grid);
        // El tamaño vive en la cuadrícula, y `layout` lo consulta mientras se dibuja.
        self.grid.w = g.w;
        self.grid.h = g.h;
        self.hits.clear();
        self.cursor = None;
        let t = self.theme.clone();
        g.fill(Rect::new(0, 0, g.w, g.h), t.fg, t.bg);
        if g.w < 24 || g.h < 8 {
            g.put(0, 0, g.w, "Ventana muy pequeña", t.fg, t.bg, 0);
            self.grid = g;
            return;
        }
        let l = self.layout();
        self.draw_tabs(&mut g, l.tabs, &t);
        if self.docs.is_empty() {
            self.draw_welcome(&mut g, l.editor, &t);
        } else {
            self.draw_editor(&mut g, l.editor, &t);
        }
        if self.term_open {
            self.draw_term(&mut g, l.term, &t);
        }
        if self.side {
            self.draw_tree(&mut g, l.side, &t);
        }
        self.draw_status(&mut g, l.status, &t);
        self.draw_comp(&mut g, &t);
        self.draw_overlay(&mut g, &t);
        self.grid = g;
    }

    fn draw_tabs(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        g.fill(r, t.dim, t.panel);
        let mut x = r.x;
        if self.narrow() {
            g.put(x, r.y, r.x + r.w, " ≡ ", t.accent, t.panel, BOLD);
            self.hits.push((Rect::new(x, r.y, 3, 1), Hit::Cmd("tree")));
            x += 3;
        }
        let max = r.x + r.w;
        let tabs: Vec<(String, Icon, bool)> = self.docs.iter().map(|d| (clip(&d.name(), 24), icons::file(&d.name()), d.dirty())).collect();
        let width = |i: usize| sw(&tabs[i].0) + sw(&self.icon(tabs[i].1).clone()) + 6;
        // Si no caben todas, se arranca desde la primera que deja ver la activa.
        let mut first = 0;
        while first < self.tab && (first..=self.tab).map(width).sum::<usize>() > max - x {
            first += 1;
        }
        for (i, (name, icon, dirty)) in tabs.iter().enumerate().skip(first) {
            if x + 4 >= max {
                break;
            }
            let on = i == self.tab;
            let bg = if on { t.bg } else { t.panel };
            let a = x;
            x = g.put(x, r.y, max, if on { "▎" } else { " " }, t.accent, bg, 0);
            x = g.put(x, r.y, max, &self.icon(*icon), if t.light { mix(icon.color, 0, 0.3) } else { icon.color }, bg, BOLD);
            x = g.put(x, r.y, max, " ", t.fg, bg, 0);
            x = g.put(x, r.y, max, name, if on { t.fg } else { t.dim }, bg, if on { BOLD } else { 0 });
            self.hits.push((Rect::new(a, r.y, x - a, 1), Hit::Tab(i)));
            let b = x;
            x = g.put(x, r.y, max, if *dirty { " ● " } else { " × " }, if *dirty { t.modi } else { t.dim }, bg, 0);
            self.hits.push((Rect::new(b, r.y, x - b, 1), Hit::CloseTab(i)));
            x = g.put(x, r.y, max, " ", t.dim, t.panel, 0);
        }
    }

    fn draw_tree(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        g.fill(r, t.fg, t.panel);
        self.hits.push((r, Hit::TreeBg));
        let on = self.focus == Focus::Tree;
        let name = self.root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "/".into());
        let max = r.x + r.w - 1;
        g.put(r.x + 1, r.y, max - 4, &clip(&name, r.w.saturating_sub(7)), if on { t.accent } else { t.fg }, t.panel, BOLD);
        g.put(max - 3, r.y, max, "+", t.accent, t.panel, BOLD);
        self.hits.push((Rect::new(max - 4, r.y, 3, 1), Hit::Cmd("new-file")));
        let help = on && r.h > 14;
        let h = r.h - 1 - if help { 2 } else { 0 };
        if on {
            // Solo sigue a la selección cuando se navega con el teclado.
            if self.tree_sel < self.tree_top {
                self.tree_top = self.tree_sel;
            } else if self.tree_sel >= self.tree_top + h {
                self.tree_top = self.tree_sel + 1 - h;
            }
        }
        let active = self.docs.get(self.tab).and_then(|d| d.path.clone());
        for row in 0..h {
            let i = self.tree_top + row;
            let Some(n) = self.tree.get(i) else { break };
            let y = r.y + 1 + row;
            let sel = i == self.tree_sel && on;
            let cur = active.as_ref() == Some(&n.path);
            let bg = if sel { t.sel } else if cur { t.line } else { t.panel };
            g.fill(Rect::new(r.x, y, r.w, 1), t.fg, bg);
            let mut x = r.x + 1;
            for _ in 0..n.depth {
                x = g.put(x, y, max, "│ ", mix(t.panel, t.dim, 0.45), bg, 0);
            }
            let git = if n.dir { self.git_dirs.contains(&n.path).then_some(Git::Mod) } else { self.git.get(&n.path).copied() };
            let faded = matches!(n.name.as_str(), "node_modules" | "target" | "dist" | "build" | "__pycache__" | ".venv" | "venv");
            let color = match git {
                Some(Git::New) => t.add,
                Some(Git::Mod) => t.modi,
                Some(Git::Del) => t.del,
                None if faded => t.dim,
                None if cur => t.accent,
                None => t.fg,
            };
            if n.dir {
                x = g.put(x, y, max, if n.open { "▾ " } else { "▸ " }, t.dim, bg, 0);
                if self.nerd {
                    let f = if n.open { icons::FOLDER_OPEN } else { icons::FOLDER };
                    x = g.put(x, y, max, &format!("{f}  "), if faded { t.dim } else { t.accent }, bg, 0);
                }
            } else {
                let ic = icons::file(&n.name);
                x = g.put(x, y, max, &self.icon(ic), if t.light { mix(ic.color, 0, 0.3) } else { ic.color }, bg, BOLD);
                x = g.put(x, y, max, " ", t.fg, bg, 0);
            }
            g.put(x, y, max - 1, &clip(&n.name, (max - 1).saturating_sub(x)), color, bg, if n.dir { BOLD } else { 0 });
            if let (Some(k), false) = (git, n.dir) {
                g.put(max - 1, y, max, match k { Git::New => "N", Git::Mod => "M", Git::Del => "D" }, color, bg, BOLD);
            }
            self.hits.push((Rect::new(r.x, y, r.w, 1), Hit::Tree(i)));
        }
        if self.tree.is_empty() {
            g.put(r.x + 1, r.y + 2, max, "Carpeta vacía", t.dim, t.panel, 0);
        }
        if help {
            let y = r.y + r.h - 1;
            let mut x = r.x + 1;
            for (k, n, id) in [("n", "crear", "new-file"), ("r", "renombrar", "rename"), ("d", "borrar", "delete")] {
                let a = x;
                x = g.put(x, y, max, k, t.accent, t.panel, BOLD);
                x = g.put(x, y, max, &format!(" {n}  "), t.dim, t.panel, 0);
                self.hits.push((Rect::new(a, y, x - a, 1), Hit::Cmd(id)));
            }
        }
        for y in r.y..r.y + r.h {
            if let Some(c) = g.at(r.x + r.w - 1, y) {
                c.ch = '▕';
                c.fg = mix(t.panel, t.dim, 0.35);
            }
        }
        if self.narrow() {
            self.hits.push((Rect::new(r.x + r.w, 0, g.w - r.w, r.h), Hit::Cmd("sidebar")));
        } else {
            self.hits.push((Rect::new(r.x + r.w - 1, r.y, 1, r.h), Hit::SideEdge));
        }
    }

    fn draw_welcome(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        self.hits.push((r, Hit::Editor));
        let rows: [(&str, &str, &str); 6] = [
            ("Ctrl+P", "Abrir un archivo por su nombre", "files"),
            ("F1", "Buscar cualquier comando", "commands"),
            ("Alt+F", "Buscar texto en todo el proyecto", "grep"),
            ("Ctrl+E", "Ir al explorador de archivos", "tree"),
            ("Ctrl+J", "Abrir la terminal", "term"),
            ("Ctrl+Q", "Salir", "quit"),
        ];
        let w = 46.min(r.w.saturating_sub(2));
        let x = r.x + (r.w - w) / 2;
        let mut y = r.y + r.h.saturating_sub(14) / 2;
        let end = r.y + r.h;
        let max = x + w;
        if r.h > 13 {
            g.put(x, y, max, "▀█▀ ▀▄▀", t.accent, t.bg, BOLD);
            g.put(x, y + 1, max, " █  █ █", t.accent, t.bg, BOLD);
            g.put(x + 10, y, max, "Tu editor en la terminal", t.fg, t.bg, BOLD);
            g.put(x + 10, y + 1, max, "Todo empieza con F1", t.dim, t.bg, 0);
            y += 4;
        }
        for (k, n, id) in rows {
            if y >= end {
                return;
            }
            g.put(x, y, max, k, t.accent, t.bg, BOLD);
            g.put(x + 10, y, max, n, t.fg, t.bg, 0);
            self.hits.push((Rect::new(x, y, w, 1), Hit::Cmd(id)));
            y += 1;
        }
        if y + 2 < end {
            y += 1;
            let mut a = x;
            for f in ["a.rs", "a.py", "a.js", "a.html", "a.ino", "a.md"] {
                let i = icons::file(f);
                a = g.put(a, y, max, &self.icon(i), if t.light { mix(i.color, 0, 0.3) } else { i.color }, t.bg, BOLD);
                a = g.put(a, y, max, " ", t.fg, t.bg, 0);
            }
            let s = if self.nerd { "¿Ves cuadritos? Pulsa F6" } else { "¿Tienes una Nerd Font? F6 pone logos" };
            g.put(x, y + 1, max, s, t.dim, t.bg, 0);
            self.hits.push((Rect::new(x, y, w, 2), Hit::Cmd("icons")));
        }
    }

    fn draw_editor(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        self.hits.push((r, Hit::Editor));
        let gw = self.gutter();
        let tr = self.text_rect();
        if self.find.is_some() {
            self.draw_find(g, Rect::new(r.x, r.y, r.w, self.find_rows()), t);
        }
        let q = self.find.as_ref().map(|f| f.q.s.clone()).unwrap_or_default();
        let focused = self.focus == Focus::Editor && self.overlay.is_none();
        let finding = self.find.as_ref().map(|f| f.active).unwrap_or(false);
        let diags = self.diags_here().to_vec();
        let tone = [t.del, t.modi, t.accent];
        let d = &mut self.docs[self.tab];
        if d.follow && tr.h > 0 && tr.w > 0 {
            d.follow = false;
            let m = 3.min(tr.h.saturating_sub(1) / 2);
            if d.cur.l < d.top + m {
                d.top = d.cur.l.saturating_sub(m);
            } else if d.cur.l + m >= d.top + tr.h {
                d.top = (d.cur.l + m + 1).saturating_sub(tr.h);
            }
            let v = d.vcol(d.cur);
            if v < d.left {
                d.left = v.saturating_sub(8);
            } else if v >= d.left + tr.w {
                d.left = v + 8 - tr.w.min(v + 8);
            }
        }
        d.top = d.top.min(d.lines.len() - 1);
        let sel = d.sel();
        let br = d.bracket();
        let unit = if d.indent == "\t" { TAB } else { d.indent.len().max(1) };
        let guide = mix(t.bg, t.dim, 0.35);
        for row in 0..tr.h {
            let l = d.top + row;
            let y = tr.y + row;
            if l >= d.lines.len() {
                break;
            }
            let here = l == d.cur.l;
            let bg = if here && sel.is_none() { t.line } else { t.bg };
            g.fill(Rect::new(r.x, y, r.w - 1, 1), t.fg, bg);
            let n = format!("{:>w$}", l + 1, w = gw - if gw > 5 { 2 } else { 1 });
            let mine: Vec<&crate::js::Diag> = diags.iter().filter(|d| d.a.l <= l && l <= d.b.l).collect();
            let worst = mine.iter().filter(|d| d.a.l == l).map(|d| d.sev.min(2)).min();
            g.put(r.x, y, tr.x, &n, worst.map(|s| tone[s as usize]).unwrap_or(if here { t.accent } else { t.dim }), bg, if worst.is_some() { BOLD } else { 0 });
            if let (Some(s), true) = (worst, gw > 5) {
                g.put(tr.x - 2, y, tr.x, "●", tone[s as usize], bg, 0);
            }
            let st = d.state_at(l);
            let s = &d.lines[l];
            let spans = lang::line(&d.lang, s, st).0;
            let found = if s.len() < 100_000 { matches(s, &q) } else { vec![] };
            let lead = s.len() - s.trim_start().len();
            let (mut v, mut k) = (0usize, 0usize);
            // Tramos con problema en este renglón. Uno vacío se estira para que se vea.
            let marks: Vec<(usize, usize, usize)> = mine.iter().map(|d| {
                let a = if d.a.l == l { d.a.c.min(s.len()) } else { lead };
                let b = if d.b.l == l { d.b.c.min(s.len()) } else { s.len() };
                (if a == b && a == s.len() { a.saturating_sub(1) } else { a }, b.max(a + 1), d.sev.min(2) as usize)
            }).collect();
            for (i, c) in s.char_indices() {
                if v >= d.left + tr.w {
                    break;
                }
                while k < spans.len() && spans[k].1 <= i {
                    k += 1;
                }
                let tok = spans.get(k).filter(|x| x.0 <= i).map(|x| x.2).unwrap_or(Tok::Text);
                let w = adv(c, v);
                let p = Pos { l, c: i };
                let mut b = bg;
                if found.iter().any(|m| m.0 <= i && i < m.1) {
                    b = t.find;
                }
                if sel.map(|(a, e)| a <= p && p < e).unwrap_or(false) {
                    b = t.sel;
                }
                let mut at = match tok {
                    Tok::Com => ITALIC,
                    Tok::Kw | Tok::Head => BOLD,
                    _ => 0,
                };
                if br.map(|(a, e)| a == p || e == p).unwrap_or(false) {
                    at |= UNDER | BOLD;
                }
                if let Some(m) = marks.iter().filter(|m| m.0 <= i && i < m.1).min_by_key(|m| m.2) {
                    at |= UNDER;
                    b = mix(b, tone[m.2], 0.2);
                }
                if w == 0 || (v < d.left && v + w > d.left && c != '\t') {
                    v += w;
                    continue;
                }
                for j in 0..w {
                    let vx = v + j;
                    if vx < d.left || vx >= d.left + tr.w {
                        continue;
                    }
                    let blank = c == '\t' || c == ' ';
                    let (ch, fg) = if blank && i < lead && vx > 0 && vx % unit == 0 {
                        ('│', guide)
                    } else if blank {
                        (' ', t.fg)
                    } else if c.is_control() {
                        ('·', t.del)
                    } else {
                        (if j == 0 { c } else { '\0' }, t.tok[tok as usize])
                    };
                    g.set(tr.x + vx - d.left, y, Cell { ch, fg, bg: b, at });
                }
                v += w;
            }
            // El salto de línea seleccionado se ve como una celda más.
            if let Some((a, e)) = sel {
                let p = Pos { l, c: s.len() };
                if a <= p && p < e && v >= d.left && v < d.left + tr.w {
                    g.set(tr.x + v - d.left, y, Cell { ch: ' ', fg: t.fg, bg: t.sel, at: 0 });
                }
            }
        }
        // Barra de desplazamiento.
        let x = r.x + r.w - 1;
        let n = d.lines.len();
        if n > tr.h && tr.h > 0 {
            let size = (tr.h * tr.h / n).max(1);
            let a = (d.top * (tr.h - size)) / (n - tr.h).max(1);
            for y in 0..tr.h {
                let on = y >= a && y < a + size;
                g.set(x, tr.y + y, Cell { ch: if on { '▐' } else { ' ' }, fg: t.dim, bg: t.bg, at: 0 });
            }
            self.hits.push((Rect::new(x, tr.y, 1, tr.h), Hit::Scroll));
        }
        if focused && !finding {
            let v = d.vcol(d.cur);
            if d.cur.l >= d.top && d.cur.l < d.top + tr.h && v >= d.left && v <= d.left + tr.w {
                self.cursor = Some((tr.x + v - d.left, tr.y + d.cur.l - d.top));
            }
        }
    }

    fn draw_input(&mut self, g: &mut Grid, x: usize, y: usize, max: usize, i: &Input, t: &Theme, bg: u32, focus: bool) {
        let w = max.saturating_sub(x + 1);
        let c = sw(&i.s[..i.c]);
        let skip = c.saturating_sub(w);
        let mut n = 0;
        let s: String = i.s.chars().skip_while(|ch| {
            let k = n < skip;
            n += crate::grid::cw(*ch);
            k
        }).collect();
        g.put(x, y, max, &s, t.fg, if focus && i.fresh { t.sel } else { bg }, 0);
        if focus {
            self.cursor = Some((x + c - skip.min(c), y));
        }
    }

    fn draw_find(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        let f = self.find.take().unwrap();
        let bg = mix(t.panel, t.fg, 0.05);
        g.fill(r, t.fg, bg);
        self.hits.push((r, Hit::Cmd(if f.replacing { "replace" } else { "find" })));
        let d = &self.docs[self.tab];
        // Contar en archivos enormes en cada cuadro costaría más que la búsqueda.
        let info = if f.q.s.is_empty() {
            "Enter siguiente".to_string()
        } else if d.lines.len() > 50_000 {
            String::new()
        } else {
            let at = d.sel().map(|s| s.0).unwrap_or(d.cur);
            let (mut n, mut k) = (0, 0);
            for (l, s) in d.lines.iter().enumerate() {
                for m in matches(s, &f.q.s) {
                    n += 1;
                    if (Pos { l, c: m.0 }) <= at {
                        k = n;
                    }
                }
            }
            if n == 0 { "sin resultados".into() } else { format!("{} de {n}", k.max(1)) }
        };
        let max = r.x + r.w - 1;
        let ix = max.saturating_sub(sw(&info));
        g.put(ix, r.y, max, &info, if info.starts_with("sin") { t.del } else { t.dim }, bg, 0);
        let on = f.active && self.focus == Focus::Editor && self.overlay.is_none();
        let x = g.put(r.x + 1, r.y, max, "Buscar  ", t.accent, bg, BOLD);
        self.draw_input(g, x, r.y, ix.saturating_sub(1), &f.q, t, bg, on && !f.in_to);
        if f.replacing {
            let tip = if r.w > 60 { "Tab cambia de campo, Alt+Enter todos" } else { "Alt+Enter todos" };
            let ix = max.saturating_sub(sw(tip));
            g.put(ix, r.y + 1, max, tip, t.dim, bg, 0);
            let x = g.put(r.x + 1, r.y + 1, max, "Cambiar ", t.accent, bg, BOLD);
            self.draw_input(g, x, r.y + 1, ix.saturating_sub(1), &f.to, t, bg, on && f.in_to);
        }
        self.find = Some(f);
    }

    fn draw_term(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        g.fill(r, t.fg, t.panel);
        let on = self.focus == Focus::Term;
        let max = r.x + r.w;
        for x in r.x..max {
            g.set(x, r.y, Cell { ch: '─', fg: if on { t.accent } else { mix(t.bg, t.dim, 0.5) }, bg: t.panel, at: 0 });
        }
        self.hits.push((Rect::new(r.x, r.y, r.w, 1), Hit::TermEdge));
        let mut x = r.x + 2;
        for (i, tm) in self.terms.iter().enumerate() {
            let cur = i == self.term_tab;
            let a = x;
            x = g.put(x, r.y, max, &format!(" {} ", tm.title), if cur { t.fg } else { t.dim }, t.panel, if cur { BOLD } else { 0 });
            self.hits.push((Rect::new(a, r.y, x - a, 1), Hit::TermTab(i)));
            x += 1;
        }
        let a = x;
        x = g.put(x, r.y, max, " + ", t.accent, t.panel, BOLD);
        self.hits.push((Rect::new(a, r.y, x - a, 1), Hit::Cmd("term-new")));
        let tip = " Ctrl+J oculta ";
        if on && x + 20 < max {
            g.put(max - 17, r.y, max, tip, t.dim, t.panel, 0);
        }
        let b = Rect::new(r.x + 1, r.y + 1, r.w - 1, r.h - 1);
        self.hits.push((Rect::new(r.x, r.y + 1, r.w, r.h - 1), Hit::Term));
        for tm in &mut self.terms {
            tm.resize(b.w, b.h);
        }
        if let Some(tm) = self.terms.get(self.term_tab) {
            let c = tm.draw(g, b, t);
            if on && self.overlay.is_none() {
                self.cursor = c;
            }
        }
    }

    fn draw_status(&mut self, g: &mut Grid, r: Rect, t: &Theme) {
        let bg = mix(t.panel, t.fg, 0.07);
        g.fill(r, t.fg, bg);
        let max = r.x + r.w;
        let mut right: Vec<(String, u32, Option<&'static str>)> = vec![];
        if let Some(d) = self.docs.get(self.tab) {
            let n = d.sel_text().chars().count();
            if n > 0 {
                right.push((format!("{n} selec."), t.accent, None));
            }
            right.push((format!("{}:{}", d.cur.l + 1, d.lines[d.cur.l][..d.cur.c].chars().count() + 1), t.fg, Some("line")));
            if !self.narrow() {
                right.push((if d.indent == "\t" { "Tab".into() } else { format!("{} espacios", d.indent.len()) }, t.dim, None));
                if d.crlf {
                    right.push(("CRLF".into(), t.dim, None));
                }
            }
            right.push((d.lang.name.clone(), t.fg, None));
        }
        if let (Some(ms), false) = (self.boot, self.narrow()) {
            right.push((format!("listo en {ms:.1} ms"), t.accent, None));
        }
        let (bad, warn) = (self.js.count(0), self.js.count(1));
        if bad + warn > 0 {
            right.insert(0, (if self.narrow() { format!("✕{bad}") } else { format!("✕ {bad}  ▲ {warn}") }, if bad > 0 { t.del } else { t.modi }, Some("problems")));
        }
        if !self.js.status.is_empty() && !self.narrow() {
            right.insert(0, (clip(&self.js.status, (r.w / 4).max(12)), t.dim, Some(if self.js.status.contains("Alt+M") { "ext-reply" } else { "ext-bar" })));
        }
        let rw: usize = right.iter().map(|x| sw(&x.0) + 2).sum();
        let left_max = max.saturating_sub(rw + 1);
        let x = g.put(r.x, r.y, left_max, " F1 ", t.on_accent, t.accent, BOLD);
        self.hits.push((Rect::new(r.x, r.y, 4, 1), Hit::Cmd("commands")));
        let x = x + 1;
        if let Some((s, bad)) = &self.toast {
            // Un mensaje largo ocupa toda la barra.
            let full = sw(s) > left_max.saturating_sub(x);
            let m = if full { max } else { left_max };
            g.put(x, r.y, m, &clip(s, m.saturating_sub(x)), if *bad { t.del } else { t.add }, bg, BOLD);
            if full {
                return;
            }
        } else if let Some((s, c)) = (!self.js.hint.is_empty()).then(|| (self.js.hint.clone(), t.accent)).or_else(|| self.diag_now().map(|d| (d.text.clone(), tone_of(d.sev, t)))) {
            g.put(x, r.y, left_max, &clip(&s, left_max.saturating_sub(x)), c, bg, 0);
            self.hits.push((Rect::new(x, r.y, left_max.saturating_sub(x), 1), Hit::Cmd("hover")));
        } else {
            let mut x = x;
            if !self.branch.is_empty() {
                let b = if self.nerd { "\u{f126}" } else { "⎇" };
                x = g.put(x, r.y, left_max, &clip(&format!("{b} {}", self.branch), 24), t.modi, bg, 0) + 2;
            }
            if let Some(p) = self.docs.get(self.tab).and_then(|d| d.path.clone()) {
                g.put(x, r.y, left_max, &clip(&self.rel(&p), left_max.saturating_sub(x)), t.dim, bg, 0);
            }
        }
        let mut x = max.saturating_sub(rw);
        for (s, c, id) in right {
            let a = x;
            x = g.put(x, r.y, max, &s, c, bg, 0) + 2;
            if let Some(id) = id {
                self.hits.push((Rect::new(a, r.y, x - a, 1), Hit::Cmd(id)));
            }
        }
    }

    fn draw_comp(&mut self, g: &mut Grid, t: &Theme) {
        let (Some(c), Some((cx, cy))) = (&self.comp, self.cursor) else { return };
        let bg = mix(t.panel, t.fg, 0.1);
        let h = c.items.len().min(9).min(g.h.saturating_sub(4)).max(1);
        // Con muchas propuestas se ve una ventana que sigue a la elegida.
        let top = (c.sel + 1).saturating_sub(h);
        let seen = &c.items[top..(top + h).min(c.items.len())];
        let lw = seen.iter().map(|i| sw(&i.label)).max().unwrap_or(0).clamp(8, 32);
        let kw = seen.iter().map(|i| sw(&i.kind)).max().unwrap_or(0).clamp(13, 34);
        let w = (lw + kw + 4).min(g.w);
        let x = cx.saturating_sub(c.from.c.abs_diff(self.docs[self.tab].cur.c) + 1).min(g.w - w);
        let y = if cy + 1 + h < g.h { cy + 1 } else { cy.saturating_sub(h) };
        for (i, it) in seen.iter().enumerate() {
            let on = top + i == c.sel;
            let b = if on { t.sel } else { bg };
            g.fill(Rect::new(x, y + i, w, 1), t.fg, b);
            g.put(x + 1, y + i, x + 1 + lw, &clip(&it.label, lw), t.fg, b, if on { BOLD } else { 0 });
            g.put(x + lw + 2, y + i, x + w, &clip(&it.kind, (w - 1).saturating_sub(lw + 2)), t.dim, b, ITALIC);
            self.hits.push((Rect::new(x, y + i, w, 1), Hit::Comp(top + i)));
        }
    }

    fn draw_overlay(&mut self, g: &mut Grid, t: &Theme) {
        let Some(o) = self.overlay.take() else { return };
        self.cursor = None;
        self.hits.push((Rect::new(0, 0, g.w, g.h), Hit::Outside));
        if !matches!(&o, Overlay::Pal(p) if p.mode == Mode::Themes) {
            // El fondo se atenúa, salvo al probar temas.
            for c in &mut g.cells {
                c.fg = mix(c.fg, t.panel, 0.55);
                c.bg = mix(c.bg, t.panel, 0.55);
            }
        }
        let bg = mix(t.panel, t.fg, 0.08);
        let w = g.w.saturating_sub(4).min(76);
        let x = (g.w - w) / 2;
        let max = x + w - 2;
        match &o {
            Overlay::Usage { title, lines, connect, top } => {
                let wait = vec![vec![("Leyendo el uso de tus herramientas…".to_string(), crate::uso::Tone::Dim)]];
                let v = lines.as_ref().unwrap_or(&wait);
                let rows = v.len().min(g.h.saturating_sub(6)).max(1);
                let top = (*top).min(v.len().saturating_sub(rows));
                self.panel(g, Rect::new(x, 1, w, rows + 4), bg, t);
                g.put(x + 2, 2, max, title, t.accent, bg, BOLD);
                let hint = match (*connect, v.len() > rows) {
                    (true, _) => "Enter conecta Claude Code · Esc cierra",
                    (_, true) => "↑ ↓ mueve · Esc cierra",
                    _ => "Esc cierra",
                };
                g.put(max.saturating_sub(sw(hint)).max(x + 13), 2, max, hint, t.dim, bg, 0);
                for (i, l) in v.iter().skip(top).take(rows).enumerate() {
                    let mut cx = x + 2;
                    for (s, tone) in l {
                        use crate::uso::Tone::*;
                        let (c, at) = match tone {
                            Text => (t.fg, 0),
                            Dim => (t.dim, 0),
                            Accent => (t.accent, 0),
                            Warn => (t.modi, 0),
                            Bad => (t.del, 0),
                            Title => (t.fg, BOLD),
                        };
                        cx = g.put(cx, 4 + i, max, s, c, bg, at);
                    }
                }
                self.overlay = Some(match o {
                    Overlay::Usage { title, lines, connect, .. } => Overlay::Usage { title, lines, connect, top },
                    o => o,
                });
                return;
            }
            Overlay::Pal(p) => {
                let rows = p.items.len().clamp(1, (g.h.saturating_sub(6)).min(14));
                let r = Rect::new(x, 1, w, rows + 4);
                self.panel(g, r, bg, t);
                let ph = match p.mode {
                    Mode::Themes => "Escribe para filtrar los temas",
                    Mode::Store => "Buscar en Open VSX: dracula, elixir, snippets…",
                    Mode::Exts => "Enter quita la seleccionada",
                    Mode::Ask => &p.title,
                    Mode::Any => "Archivo, o > comando, # texto, @ función, : línea",
                };
                g.put(x + 2, 2, max, "❯ ", t.accent, bg, BOLD);
                if p.input.s.is_empty() {
                    g.put(x + 4, 2, max, &clip(ph, max - x - 4), if p.mode == Mode::Ask { t.fg } else { t.dim }, bg, 0);
                }
                self.draw_input(g, x + 4, 2, max, &p.input, t, bg, true);
                let mut p = p.top;
                let Overlay::Pal(q) = &o else { unreachable!() };
                if q.sel < p {
                    p = q.sel;
                } else if q.sel >= p + rows {
                    p = q.sel + 1 - rows;
                }
                for row in 0..rows {
                    let Some(it) = q.items.get(p + row) else { break };
                    let y = 4 + row;
                    let on = p + row == q.sel;
                    let b = if on { t.sel } else { bg };
                    g.fill(Rect::new(x + 1, y, w - 2, 1), t.fg, b);
                    let mut cx = x + 2;
                    if let Some(i) = it.icon {
                        cx = g.put(cx, y, max, &self.icon(i), if t.light { mix(i.color, 0, 0.3) } else { i.color }, b, BOLD) + 1;
                    }
                    // El detalle tiene asegurada la mitad; el nombre se recorta si hace falta.
                    let free = (max - cx).saturating_sub(sw(&it.label) + 2);
                    let dw = sw(&it.detail).min(free.max((max - cx) / 2));
                    let lw = (max - cx).saturating_sub(if dw > 0 { dw + 2 } else { 0 });
                    for (n, ch) in clip(&it.label, lw).chars().enumerate() {
                        let hit = it.hits.contains(&n);
                        cx = g.put(cx, y, max, ch.encode_utf8(&mut [0; 4]), if hit { t.accent } else { t.fg }, b, if hit { BOLD } else { 0 });
                    }
                    g.put(max - dw, y, max, &clip(&it.detail, dw), t.dim, b, 0);
                    self.hits.push((Rect::new(x, y, w, 1), Hit::Item(p + row)));
                }
                if q.busy {
                    g.put(max - 9, 2, max, "buscando…", t.dim, bg, ITALIC);
                }
                let mut o = o;
                if let Overlay::Pal(q) = &mut o {
                    q.top = p;
                }
                self.overlay = Some(o);
                return;
            }
            Overlay::Prompt { title, hint, input, .. } => {
                self.panel(g, Rect::new(x, 2, w, 5), bg, t);
                g.put(x + 2, 3, max, title, t.accent, bg, BOLD);
                self.draw_input(g, x + 2, 4, max, input, t, bg, true);
                g.put(x + 2, 5, max, &clip(hint, max - x - 2), t.dim, bg, 0);
            }
            Overlay::Confirm { title, text, opts, sel } => {
                let lines = wrap(text, w - 4);
                let r = Rect::new(x, 2, w, lines.len() + opts.len() + 4);
                self.panel(g, r, bg, t);
                g.put(x + 2, 3, max, title, t.accent, bg, BOLD);
                for (i, l) in lines.iter().enumerate() {
                    g.put(x + 2, 4 + i, max, l, t.fg, bg, 0);
                }
                for (i, (s, _)) in opts.iter().enumerate() {
                    let y = 5 + lines.len() + i;
                    let b = if i == *sel { t.sel } else { bg };
                    g.fill(Rect::new(x + 1, y, w - 2, 1), t.fg, b);
                    g.put(x + 2, y, max, &format!("{} {s}", if i == *sel { "❯" } else { " " }), t.fg, b, if i == *sel { BOLD } else { 0 });
                    self.hits.push((Rect::new(x, y, w, 1), Hit::Opt(i)));
                }
            }
        }
        self.overlay = Some(o);
    }
    fn panel(&mut self, g: &mut Grid, r: Rect, bg: u32, t: &Theme) {
        g.fill(r, t.fg, bg);
        let line = mix(bg, t.accent, 0.5);
        for x in r.x..r.x + r.w {
            g.set(x, r.y, Cell { ch: '▔', fg: line, bg, at: 0 });
        }
        self.hits.push((r, Hit::Overlay));
    }
}
pub fn wrap(s: &str, w: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for p in s.split(' ') {
        let l = out.last_mut().unwrap();
        if !l.is_empty() && sw(l) + 1 + sw(p) > w {
            out.push(p.into());
        } else {
            if !l.is_empty() {
                l.push(' ');
            }
            l.push_str(p);
        }
    }
    out
}
fn tone_of(sev: u8, t: &Theme) -> u32 {
    [t.del, t.modi, t.accent][sev.min(2) as usize]
}
/// Atajos para la ayuda de la línea de comandos.
pub fn keys_help() -> String {
    COMMANDS.iter().filter(|c| !c.keys.is_empty()).map(|c| format!("  {:<11} {}\n", c.keys, c.title)).collect()
}
