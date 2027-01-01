//! Extensiones en JavaScript. Aquí no se ejecuta nada: un proceso de Node con
//! `js/motor.js` las corre y los dos se hablan con una línea de JSON por mensaje.
//! Este archivo mantiene al motor al día con lo que pasa en el editor y aplica
//! lo que las extensiones piden.
use crate::app::{App, Ask, Do, Focus, Item, Mode, Overlay, Yes};
use crate::doc::{self, Pos};
use crate::ext::Snip;
use crate::host::Pipe;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Lo más grande que se le pasa al motor: más allá, cada tecla costaría.
const MAX: usize = 2 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Diag {
    pub a: Pos,
    pub b: Pos,
    /// 0 error, 1 aviso, 2 información.
    pub sev: u8,
    pub text: String,
    pub src: String,
}
/// Lo que una extensión propone para completar.
#[derive(Clone, Debug)]
pub struct Offer {
    pub i: u64,
    pub label: String,
    /// Con qué se compara lo escrito; a veces incluye el punto que va antes.
    pub filter: String,
    pub kind: String,
    pub insert: String,
    pub snippet: bool,
    /// Columna donde empieza lo que se reemplaza.
    pub c: usize,
}
struct Sent {
    v: u64,
    stamp: u64,
    dirty: bool,
    lines: usize,
}
#[derive(Default)]
pub struct Js {
    pipe: Option<Box<dyn Pipe>>,
    /// Distingue los mensajes del motor actual de los de uno que ya se cerró.
    pub gen: u64,
    key: String,
    root: PathBuf,
    pub commands: Vec<(String, String)>,
    pub status: String,
    pub hint: String,
    pub diags: HashMap<PathBuf, Vec<Diag>>,
    sent: HashMap<PathBuf, Sent>,
    active: Option<(PathBuf, Pos, Pos)>,
    rid: u64,
    /// Última respuesta de autocompletado: archivo, renglón y propuestas.
    offers: Option<(PathBuf, usize, Vec<Offer>)>,
    /// Pregunta que una extensión dejó en pantalla.
    pub asking: Option<u64>,
    typed: bool,
}
impl Js {
    fn send(&self, v: Value) {
        if let Some(p) = &self.pipe {
            p.send(&v.to_string());
        }
    }
    pub fn on(&self) -> bool {
        self.pipe.is_some()
    }
    pub fn count(&self, sev: u8) -> usize {
        self.diags.values().flatten().filter(|d| d.sev == sev).count()
    }
}
fn path_str(p: &Path) -> String {
    p.to_string_lossy().into()
}
/// A dónde va a parar una posición cuando se cambia `a..b` por algo que termina en `end`.
fn moved(p: Pos, a: Pos, b: Pos, end: Pos) -> Pos {
    if p < a {
        p
    } else if p >= b {
        Pos { l: p.l + end.l - b.l, c: if p.l == b.l { end.c + p.c - b.c } else { p.c } }
    } else {
        p.min(end)
    }
}

impl App {
    /// Arranca, reinicia o apaga el motor según las extensiones instaladas.
    pub fn js_start(&mut self, force: bool) {
        let key: Vec<String> = self.exts.iter().filter(|x| x.js).map(|x| format!("{:?} {}", x.src, x.version)).collect();
        let key = key.join("\n");
        if !force && key == self.js.key && (self.js.on() || key.is_empty()) {
            return;
        }
        let gen = self.js.gen + 1;
        self.js = Js { gen, key: key.clone(), root: self.root.clone(), ..Js::default() };
        if key.is_empty() {
            return;
        }
        match self.host.js(&self.root, !self.theme.light, gen) {
            Ok(p) => self.js.pipe = p,
            Err(e) => self.err(e),
        }
        self.js_sync();
    }
    /// La carpeta del editor cambió. Dentro del mismo proyecto el motor sigue igual.
    pub fn js_root(&mut self) {
        if self.js.on() && !self.root.starts_with(&self.js.root) {
            self.js_start(true);
        }
    }
    pub fn js_end(&mut self, gen: u64) {
        if gen == self.js.gen && self.js.on() {
            let key = std::mem::take(&mut self.js.key);
            self.js = Js { gen, key, ..Js::default() };
            self.err("Las extensiones de JavaScript se cerraron. Necesitan Node.js 18 o más nuevo; F1 y \"reiniciar\" las abre otra vez");
        }
    }
    /// Le cuenta al motor lo que cambió desde la última vez.
    pub fn js_sync(&mut self) {
        if !self.js.on() {
            return;
        }
        for d in &self.docs {
            let Some(p) = &d.path else { continue };
            let dirty = d.dirty();
            let old = self.js.sent.get(p).map(|s| (s.v, s.stamp, s.dirty, s.lines));
            if old.map(|o| (o.1, o.2)) == Some((d.stamp, dirty)) || d.lines.iter().map(|l| l.len() + 1).sum::<usize>() > MAX {
                continue;
            }
            let v = old.map(|o| o.0 + 1).unwrap_or(1);
            let mut m = json!({ "t": if old.is_some() { "change" } else { "open" }, "path": path_str(p), "text": d.text(), "v": v, "dirty": dirty });
            if old.is_none() {
                m["tab"] = json!(if d.indent == "\t" { 4 } else { d.indent.len().max(1) });
                m["tabs"] = json!(d.indent == "\t");
            }
            if let (Some(o), Some(v)) = (old, self.js.diags.get_mut(p)) {
                // Mientras llega el análisis nuevo, los avisos bajan o suben con su renglón.
                let (n, was) = (d.lines.len(), o.3);
                let from = d.cur.l.saturating_sub(n.saturating_sub(was));
                for x in v.iter_mut().filter(|x| n != was && x.a.l > from) {
                    x.a.l = (x.a.l + n).saturating_sub(was);
                    x.b.l = (x.b.l + n).saturating_sub(was);
                }
            }
            self.js.send(m);
            self.js.sent.insert(p.clone(), Sent { v, stamp: d.stamp, dirty, lines: d.lines.len() });
        }
        let gone: Vec<PathBuf> = self.js.sent.keys().filter(|p| !self.docs.iter().any(|d| d.path.as_ref() == Some(p))).cloned().collect();
        for p in gone {
            self.js.send(json!({ "t": "close", "path": path_str(&p) }));
            self.js.sent.remove(&p);
        }
        let now = self.docs.get(self.tab).and_then(|d| Some((d.path.clone()?, d.sel().map(|s| if s.0 == d.cur { s.1 } else { s.0 }).unwrap_or(d.cur), d.cur)));
        if now != self.js.active {
            if let Some((p, a, c)) = &now {
                self.js.send(json!({ "t": "active", "path": path_str(p), "l0": a.l, "c0": a.c, "l": c.l, "c": c.c, "typed": self.js.typed }));
            }
            self.js.active = now;
        }
        self.js.typed = false;
    }
    pub fn js_saved(&mut self, p: &Path) {
        self.js_sync();
        self.js.send(json!({ "t": "save", "path": path_str(p) }));
    }
    /// Pide algo que resuelve una extensión: formato, ayuda, definición…
    pub fn js_do(&mut self, what: &str) {
        if !self.js.on() {
            return self.err("Esto lo ponen las extensiones de JavaScript. Alt+X abre la tienda: prueba con prettier, eslint o ruff");
        }
        self.js_sync();
        self.js.send(json!({ "t": "do", "what": what }));
    }
    pub fn js_cmd(&mut self, id: &str) {
        self.js_sync();
        self.js.send(json!({ "t": "cmd", "id": id }));
    }
    pub fn js_reply(&mut self, rid: u64, v: Value) {
        if self.js.asking == Some(rid) {
            self.js.asking = None;
        }
        self.js.send(json!({ "t": "reply", "rid": rid, "value": v }));
    }
    /// Si la pregunta ya no está en pantalla, la extensión debe saberlo.
    pub fn js_tidy(&mut self) {
        let Some(rid) = self.js.asking else { return };
        let here = match &self.overlay {
            Some(Overlay::Pal(p)) => p.mode == Mode::Ask,
            Some(Overlay::Prompt { ask: Ask::Js(r), .. }) => *r == rid,
            Some(Overlay::Confirm { opts, .. }) => opts.iter().any(|o| matches!(o.1, Yes::Js(r, _) if r == rid)),
            _ => false,
        };
        if !here {
            self.js_reply(rid, Value::Null);
        }
    }

    // ---- autocompletado ----
    pub fn js_complete(&mut self, force: bool) {
        if !self.js.on() || self.docs.get(self.tab).map(|d| d.path.is_none()).unwrap_or(true) {
            return;
        }
        self.js.typed = true;
        self.js_sync();
        self.js.rid += 1;
        let d = &self.docs[self.tab];
        let p = path_str(d.path.as_ref().unwrap());
        self.js.send(json!({ "t": "complete", "rid": self.js.rid, "path": p, "l": d.cur.l, "c": d.cur.c, "force": force }));
    }
    /// Propuestas de la última respuesta que todavía encajan con lo escrito.
    pub fn js_offers(&self) -> Vec<Offer> {
        let (Some((p, l, v)), Some(d)) = (&self.js.offers, self.docs.get(self.tab)) else { return vec![] };
        if d.path.as_ref() != Some(p) || d.cur.l != *l {
            return vec![];
        }
        let line = &d.lines[*l];
        v.iter().filter(|o| {
            line.get(o.c..d.cur.c).map(|w| w.chars().all(|c| !c.is_whitespace()) && (w.is_empty() || o.filter.to_lowercase().contains(&w.to_lowercase()))).unwrap_or(false)
        }).cloned().collect()
    }
    pub fn js_take(&mut self, o: &Offer) {
        let Some(d) = self.docs.get(self.tab) else { return };
        let from = d.clamp(Pos { l: d.cur.l, c: o.c.min(d.cur.c) });
        self.js.offers = None;
        if o.snippet {
            self.insert_snip(from, &Snip { prefix: String::new(), body: o.insert.clone(), desc: String::new() });
        } else {
            let d = &mut self.docs[self.tab];
            let cur = d.cur;
            d.replace(from, cur, &o.insert);
        }
        self.js_sync();
        if let Some(p) = &self.docs[self.tab].path {
            self.js.send(json!({ "t": "took", "path": path_str(p), "i": o.i }));
        }
    }

    // ---- avisos ----
    pub fn diags_here(&self) -> &[Diag] {
        self.docs.get(self.tab).and_then(|d| self.js.diags.get(d.path.as_ref()?)).map(|v| v.as_slice()).unwrap_or(&[])
    }
    /// El aviso más grave del renglón del cursor; si está justo encima de uno, ese.
    pub fn diag_now(&self) -> Option<&Diag> {
        let c = self.docs.get(self.tab)?.cur;
        self.diags_here().iter().filter(|d| d.a.l <= c.l && c.l <= d.b.l).min_by_key(|d| (!(d.a <= c && c <= d.b), d.sev))
    }
    pub fn next_diag(&mut self) {
        let Some(c) = self.docs.get(self.tab).map(|d| d.cur) else { return };
        let mut v: Vec<Pos> = self.diags_here().iter().map(|d| d.a).collect();
        v.sort();
        match v.iter().find(|p| **p > c).or(v.first()).copied() {
            Some(p) => {
                let d = &mut self.docs[self.tab];
                d.go(d.clamp(p), false);
                self.focus = Focus::Editor;
            }
            None => self.say("No hay problemas en este archivo"),
        }
    }
    pub fn diag_items(&self, q: &str) -> Vec<Item> {
        let mut v: Vec<(&PathBuf, &Diag)> = self.js.diags.iter().flat_map(|(p, v)| v.iter().map(move |d| (p, d))).collect();
        v.sort_by(|a, b| (a.1.sev, a.0, a.1.a).cmp(&(b.1.sev, b.0, b.1.a)));
        v.into_iter().filter_map(|(p, d)| {
            let (_, hits) = crate::app::fuzzy(q, &d.text)?;
            let mark = ["✕ ", "▲ ", "· "][d.sev.min(2) as usize];
            Some(Item { icon: None, label: format!("{mark}{}", d.text), detail: format!("{}:{}", self.rel(p), d.a.l + 1), hits: hits.iter().map(|h| h + 2).collect(), act: Do::Open(p.clone(), Some(d.a)) })
        }).collect()
    }

    // ---- mensajes del motor ----
    pub fn js_msg(&mut self, gen: u64, m: Value) {
        if gen != self.js.gen {
            return;
        }
        let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
        let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0) as usize;
        let rid = m["rid"].as_u64().unwrap_or(0);
        let path = PathBuf::from(s("path"));
        let doc = self.docs.iter().position(|d| d.path.as_ref() == Some(&path));
        match m["t"].as_str().unwrap_or("") {
            "ready" => self.js.commands = m["commands"].as_array().into_iter().flatten().filter_map(|c| Some((c["id"].as_str()?.into(), c["title"].as_str()?.into()))).collect(),
            "msg" => self.toast = Some((s("text"), m["err"] == true)),
            "status" => self.js.status = s("text"),
            "hint" => self.js.hint = s("text"),
            "diag" => {
                let v: Vec<Diag> = m["items"].as_array().into_iter().flatten().map(|x| Diag { a: Pos { l: n(x, "l"), c: n(x, "c") }, b: Pos { l: n(x, "l2"), c: n(x, "c2") }, sev: n(x, "sev") as u8, text: x["text"].as_str().unwrap_or("").into(), src: x["src"].as_str().unwrap_or("").into() }).collect();
                if v.is_empty() {
                    self.js.diags.remove(&path);
                } else {
                    self.js.diags.insert(path, v);
                }
            }
            "indent" => {
                if let Some(i) = doc {
                    self.docs[i].indent = if m["tabs"] == true { "\t".into() } else { " ".repeat(n(&m, "size").clamp(1, 16)) };
                }
            }
            "open" => {
                let ok = self.open(&path, None);
                if ok && m["l"].as_i64().unwrap_or(-1) >= 0 {
                    let d = &mut self.docs[self.tab];
                    if m["l0"].is_u64() {
                        d.go(d.clamp(Pos { l: n(&m, "l0"), c: n(&m, "c0") }), false);
                    }
                    d.go(d.clamp(Pos { l: n(&m, "l"), c: n(&m, "c") }), m["l0"].is_u64() && (n(&m, "l0"), n(&m, "c0")) != (n(&m, "l"), n(&m, "c")));
                }
                self.js_sync();
                if rid > 0 {
                    self.js_reply(rid, json!(ok));
                }
            }
            "edit" => {
                // Si el texto cambió mientras la extensión pensaba, sus posiciones ya no sirven.
                let ok = doc.filter(|i| self.js.sent.get(&path).map(|x| x.stamp == self.docs[*i].stamp && m["v"] == x.v).unwrap_or(false));
                if let Some(i) = ok {
                    self.comp = None;
                    let d = &mut self.docs[i];
                    let (mut cur, mut anchor, top) = (d.cur, d.anchor, d.top);
                    d.group(|d| {
                        for e in m["edits"].as_array().into_iter().flatten() {
                            let (a, b) = (d.clamp(Pos { l: n(e, "l"), c: n(e, "c") }), d.clamp(Pos { l: n(e, "l2"), c: n(e, "c2") }));
                            if a <= b {
                                let end = d.replace(a, b, e["text"].as_str().unwrap_or(""));
                                cur = moved(cur, a, b, end);
                                anchor = anchor.map(|p| moved(p, a, b, end));
                            }
                        }
                    });
                    d.cur = d.clamp(cur);
                    d.anchor = anchor.map(|p| d.clamp(p));
                    d.top = top;
                    self.js_sync();
                }
                self.js_reply(rid, json!(ok.is_some()));
            }
            "snippet" => {
                if let Some(i) = doc {
                    self.go_tab(i);
                    let d = &mut self.docs[i];
                    let (a, b) = (d.clamp(Pos { l: n(&m, "l"), c: n(&m, "c") }), d.clamp(Pos { l: n(&m, "l2"), c: n(&m, "c2") }));
                    d.go(b, false);
                    self.insert_snip(a.min(b), &Snip { prefix: String::new(), body: s("text"), desc: String::new() });
                    self.js_sync();
                }
                self.js_reply(rid, json!(doc.is_some()));
            }
            "save" => {
                let ok = doc.map(|i| self.save(i, false)).unwrap_or(false);
                self.js_reply(rid, json!(ok));
            }
            "comp" => {
                let here = self.docs.get(self.tab).map(|d| (d.path.as_ref() == Some(&path), d.cur.l));
                if rid != self.js.rid || self.overlay.is_some() || self.focus != Focus::Editor {
                    return;
                }
                let v: Vec<Offer> = m["items"].as_array().into_iter().flatten().map(|x| {
                    let t = |k: &str| x[k].as_str().unwrap_or("").to_string();
                    Offer { i: x["i"].as_u64().unwrap_or(0), label: t("label"), filter: t("filter"), kind: [t("kind"), t("detail")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  "), insert: t("insert"), snippet: x["snippet"] == true, c: n(x, "c") }
                }).collect();
                self.js.offers = match here {
                    Some((true, l)) if l == n(&m, "l") && !v.is_empty() => Some((path, l, v)),
                    _ => None,
                };
                // Lo que ya se había elegido con las flechas se conserva.
                let keep = self.comp.as_ref().filter(|c| c.touched).map(|c| c.items[c.sel].label.clone());
                self.suggest();
                if let (Some(k), Some(c)) = (keep, &mut self.comp) {
                    if let Some(i) = c.items.iter().position(|x| x.label == k) {
                        (c.sel, c.touched) = (i, true);
                    }
                }
            }
            "pick" => {
                let v: Vec<(String, String)> = m["items"].as_array().into_iter().flatten().map(|x| (x["label"].as_str().unwrap_or("").into(), x["detail"].as_str().unwrap_or("").into())).collect();
                self.comp = None;
                self.js_drop();
                self.js.asking = Some(rid);
                if v.len() <= 4 {
                    let opts = v.iter().enumerate().map(|(i, (a, b))| (if b.is_empty() { a.clone() } else { format!("{a}  ·  {b}") }, Yes::Js(rid, i))).collect();
                    self.overlay = Some(Overlay::Confirm { title: "Extensiones".into(), text: s("title"), opts, sel: 0 });
                } else {
                    self.ask_list(s("title"), v);
                }
            }
            "input" => {
                self.comp = None;
                self.js_drop();
                self.js.asking = Some(rid);
                self.prompt(&s("title"), &s("hint"), &s("value"), Ask::Js(rid));
                if let Some(Overlay::Prompt { input, .. }) = &mut self.overlay {
                    input.fresh = !input.s.is_empty();
                }
            }
            "info" => {
                let w = self.grid.w.saturating_sub(8).min(72);
                let lines = s("text").lines().flat_map(|l| crate::ui::wrap(l, w)).map(|l| vec![(l, crate::uso::Tone::Text)]).collect();
                self.comp = None;
                self.overlay = Some(Overlay::Usage { title: s("title"), lines: Some(lines), connect: false, top: 0 });
            }
            "term" => self.term_send(&s("cmd")),
            "clip" => {
                self.host.copy(&s("text"));
                self.clip = s("text");
            }
            "disk" => self.refresh(),
            "restart" => self.js_start(true),
            _ => {}
        }
        self.js_tidy();
    }
    /// Una pregunta nueva reemplaza a la anterior, que queda sin respuesta.
    fn js_drop(&mut self) {
        if let Some(r) = self.js.asking {
            self.js_reply(r, Value::Null);
        }
    }
}
/// ¿Vale la pena preguntar por propuestas después de esta letra?
pub fn triggers(c: char) -> bool {
    doc::is_word(c) || !c.is_whitespace()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_se_acomoda() {
        let p = |l, c| Pos { l, c };
        // Cambio antes en el mismo renglón, en renglones de arriba, después y alrededor.
        assert_eq!(moved(p(1, 8), p(1, 0), p(1, 4), p(1, 2)), p(1, 6));
        assert_eq!(moved(p(5, 3), p(1, 0), p(3, 0), p(1, 0)), p(3, 3));
        assert_eq!(moved(p(1, 2), p(1, 5), p(1, 9), p(1, 5)), p(1, 2));
        assert_eq!(moved(p(2, 9), p(1, 0), p(4, 0), p(2, 4)), p(2, 4));
    }
}
