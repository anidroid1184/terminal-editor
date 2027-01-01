//! Estado del editor y todo lo que pasa cuando llega una tecla o un clic.
use crate::doc::{self, Doc, Pos};
use crate::ext::{self, Act, Ctx, Ext, Scripts, Snip};
use crate::grid::{Ev, Grid, Key, Mouse, Rect, ALT, CTRL, K, SHIFT};
use crate::host::{Git, Host, Msg, StoreItem};
use crate::icons::{self, Icon};
use crate::term::Term;
use crate::theme::{self, Theme};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Editor,
    Tree,
    Term,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Tree(usize),
    TreeBg,
    Tab(usize),
    CloseTab(usize),
    Editor,
    Term,
    TermTab(usize),
    Item(usize),
    Opt(usize),
    Overlay,
    Outside,
    Comp(usize),
    Cmd(&'static str),
    SideEdge,
    TermEdge,
    Scroll,
}
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
    pub depth: usize,
    pub open: bool,
}
/// Campo de texto de una línea.
#[derive(Default, Clone)]
pub struct Input {
    pub s: String,
    pub c: usize,
    /// Lo que ya venía escrito se reemplaza con la primera letra.
    pub fresh: bool,
}
impl Input {
    pub fn new(s: &str) -> Input {
        Input { s: s.into(), c: s.len(), fresh: false }
    }
    /// Devuelve true si el texto cambió.
    pub fn key(&mut self, k: Key) -> bool {
        if std::mem::take(&mut self.fresh) && matches!(k.k, K::Char(_) | K::Back | K::Del) && k.m == 0 {
            self.s.clear();
            self.c = 0;
            if !matches!(k.k, K::Char(_)) {
                return true;
            }
        }
        match k.k {
            K::Char(c) if k.m == 0 => {
                self.s.insert(self.c, c);
                self.c += c.len_utf8();
                return true;
            }
            K::Char('u') if k.m == CTRL => {
                self.s.clear();
                self.c = 0;
                return true;
            }
            K::Back if k.m & CTRL > 0 => return self.back_word(),
            K::Char('h' | 'w') if k.m == CTRL => return self.back_word(),
            K::Back => {
                if let Some(c) = self.s[..self.c].chars().next_back() {
                    self.c -= c.len_utf8();
                    self.s.remove(self.c);
                    return true;
                }
            }
            K::Del if self.c < self.s.len() => {
                self.s.remove(self.c);
                return true;
            }
            K::Left => self.c -= self.s[..self.c].chars().next_back().map(char::len_utf8).unwrap_or(0),
            K::Right => self.c += self.s[self.c..].chars().next().map(char::len_utf8).unwrap_or(0),
            K::Home => self.c = 0,
            K::End => self.c = self.s.len(),
            _ => {}
        }
        false
    }
    fn back_word(&mut self) -> bool {
        let t = self.s[..self.c].trim_end_matches(|c: char| !doc::is_word(c)).trim_end_matches(doc::is_word).len();
        self.s.replace_range(t..self.c, "");
        self.c = t;
        true
    }
    pub fn paste(&mut self, s: &str) {
        if std::mem::take(&mut self.fresh) {
            self.s.clear();
            self.c = 0;
        }
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        self.s.insert_str(self.c, &s);
        self.c += s.len();
    }
}
#[derive(Clone, Debug)]
pub enum Do {
    Open(PathBuf, Option<Pos>),
    Goto(Pos),
    Cmd(String),
    Theme(usize),
    Install(String),
    Remove(PathBuf, String),
    /// Respuesta a una lista que mostró una extensión.
    Reply(usize),
    None,
}
pub struct Item {
    pub icon: Option<Icon>,
    pub label: String,
    pub detail: String,
    pub hits: Vec<usize>,
    pub act: Do,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Any,
    Themes,
    Store,
    Exts,
    /// Lista que puso una extensión.
    Ask,
}
pub struct Pal {
    pub input: Input,
    pub sel: usize,
    pub top: usize,
    pub items: Vec<Item>,
    pub mode: Mode,
    pub busy: bool,
    /// Solo en `Ask`: la pregunta y todas sus opciones.
    pub title: String,
    pub all: Vec<(String, String)>,
}
#[derive(Clone)]
pub enum Ask {
    SaveAs(usize),
    NewFile(PathBuf),
    Rename(PathBuf),
    Js(u64),
}
#[derive(Clone)]
pub enum Yes {
    SaveClose(usize),
    DropClose(usize),
    SaveQuit,
    Quit,
    Delete(PathBuf),
    Uninstall(PathBuf),
    Overwrite(usize),
    Reload(usize),
    Connect,
    Js(u64, usize),
    No,
}
pub enum Overlay {
    Pal(Pal),
    Prompt { title: String, hint: String, input: Input, ask: Ask },
    /// Panel para leer: el uso de IA o la ayuda de una extensión. Las líneas (o nada mientras
    /// se calculan), si falta conectar Claude Code y desde dónde se ve.
    Usage { title: String, lines: Option<Vec<crate::uso::Line>>, connect: bool, top: usize },
    Confirm { title: String, text: String, opts: Vec<(String, Yes)>, sel: usize },
}
#[derive(Default)]
pub struct Find {
    pub q: Input,
    pub to: Input,
    pub replacing: bool,
    pub in_to: bool,
    pub active: bool,
}
#[derive(Clone)]
pub enum Put {
    Word,
    Snip(Snip),
    Ext(crate::js::Offer),
}
#[derive(Clone)]
pub struct CompItem {
    pub label: String,
    pub kind: String,
    pub put: Put,
}
pub struct Comp {
    pub from: Pos,
    pub items: Vec<CompItem>,
    pub sel: usize,
    pub touched: bool,
}

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub keys: &'static str,
}
const fn c(id: &'static str, title: &'static str, keys: &'static str) -> Command {
    Command { id, title, keys }
}
pub static COMMANDS: &[Command] = &[
    c("files", "Abrir archivo por nombre", "Ctrl+P"),
    c("commands", "Buscar un comando", "F1"),
    c("grep", "Buscar texto en todo el proyecto", "Alt+F"),
    c("symbols", "Ir a una función o clase de este archivo", "Alt+O"),
    c("line", "Ir a la línea…", "Ctrl+G"),
    c("save", "Guardar", "Ctrl+S"),
    c("save-as", "Guardar como…", ""),
    c("new", "Archivo nuevo sin nombre", "Ctrl+N"),
    c("new-file", "Crear archivo o carpeta en el explorador", ""),
    c("rename", "Renombrar o mover el archivo seleccionado", "F2"),
    c("close", "Cerrar pestaña", "Ctrl+W"),
    c("next", "Pestaña siguiente", "Ctrl+PgDn"),
    c("prev", "Pestaña anterior", "Ctrl+PgUp"),
    c("undo", "Deshacer", "Ctrl+Z"),
    c("redo", "Rehacer", "Ctrl+Y"),
    c("find", "Buscar en este archivo", "Ctrl+F"),
    c("replace", "Buscar y reemplazar", "Ctrl+R"),
    c("comment", "Comentar o descomentar", "Ctrl+/"),
    c("move-up", "Subir línea", "Alt+↑"),
    c("move-down", "Bajar línea", "Alt+↓"),
    c("dup", "Duplicar línea", "Ctrl+D"),
    c("del-line", "Borrar línea", "Ctrl+K"),
    c("all", "Seleccionar todo", "Ctrl+A"),
    c("sidebar", "Mostrar u ocultar el explorador", "Ctrl+B"),
    c("tree", "Ir al explorador", "Ctrl+E"),
    c("term", "Mostrar u ocultar la terminal", "Ctrl+J"),
    c("term-new", "Abrir otra terminal", ""),
    c("term-close", "Cerrar la terminal actual", ""),
    c("theme", "Cambiar tema de color", ""),
    c("icons", "Cambiar entre iconos Nerd Font e insignias", "F6"),
    c("fix", "Arreglos rápidos para este punto", "Alt+Enter"),
    c("format", "Dar formato al archivo", "Alt+Shift+F"),
    c("autoformat", "Dar formato al guardar: activar o quitar", ""),
    c("hover", "Mostrar qué es lo que está bajo el cursor", "Alt+I"),
    c("def", "Ir a la definición", "F12"),
    c("refs", "Buscar dónde se usa", "Shift+F12"),
    c("impl", "Ir a la implementación", ""),
    c("type", "Ir al tipo", ""),
    c("rename-symbol", "Cambiar este nombre en todo el proyecto", "Alt+R"),
    c("problems", "Ver errores y avisos", "Alt+P"),
    c("next-problem", "Ir al siguiente problema", "F8"),
    c("follow", "Explorador: seguir la carpeta de la terminal o quedarse quieto", ""),
    c("store", "Extensiones: buscar e instalar de la tienda", "Alt+X"),
    c("exts", "Extensiones: ver y quitar las instaladas", ""),
    c("ext-reply", "Extensiones: responder al último aviso", "Alt+M"),
    c("ext-bar", "Extensiones: botones de la barra", ""),
    c("ext-settings", "Extensiones: abrir su configuración (settings.json)", ""),
    c("ext-trust", "Extensiones: confiar en esta carpeta", ""),
    c("ext-log", "Extensiones: ver su registro", ""),
    c("ext-restart", "Extensiones: reiniciar las de JavaScript", ""),
    c("usage", "Uso de IA: Claude Code, Codex, Gemini y Cursor", "Alt+U"),
    c("usage-claude", "Uso de IA: conectar Claude Code para ver tus límites", ""),
    c("refresh", "Recargar explorador y Git", ""),
    c("quit", "Salir", "Ctrl+Q"),
];

pub struct App {
    pub host: Box<dyn Host>,
    pub root: PathBuf,
    pub grid: Grid,
    pub cursor: Option<(usize, usize)>,
    pub docs: Vec<Doc>,
    pub tab: usize,
    pub focus: Focus,
    pub tree: Vec<Node>,
    pub tree_sel: usize,
    pub tree_top: usize,
    expanded: HashSet<PathBuf>,
    pub side: bool,
    pub side_w: usize,
    pub term_open: bool,
    pub term_h: usize,
    pub terms: Vec<Term>,
    pub term_tab: usize,
    term_next: usize,
    pub overlay: Option<Overlay>,
    pub find: Option<Find>,
    pub comp: Option<Comp>,
    pub theme: Theme,
    pub exts: Vec<Ext>,
    pub exts_ready: bool,
    want_theme: String,
    scripts: Option<Scripts>,
    snips: HashMap<String, Vec<Snip>>,
    files: Vec<PathBuf>,
    indexed: bool,
    grep: (u64, Vec<crate::host::Hit>),
    store: (u64, Result<Vec<StoreItem>, String>),
    pub installing: bool,
    pub git: HashMap<PathBuf, Git>,
    pub git_dirs: HashSet<PathBuf>,
    pub branch: String,
    pub hits: Vec<(Rect, Hit)>,
    pub toast: Option<(String, bool)>,
    pub quit: bool,
    pub nerd: bool,
    pub boot: Option<f64>,
    pub clip: String,
    pub js: crate::js::Js,
    /// El explorador sigue a la terminal cuando allí se cambia de carpeta.
    pub follow_cd: bool,
    /// Milisegundos, los pone el bucle principal.
    pub now: u64,
    click: (u64, usize, usize, u8),
    drag: Option<Hit>,
    pub term_dirty: bool,
}

impl App {
    pub fn new(host: Box<dyn Host>, root: PathBuf, cfg: &Value, w: usize, h: usize) -> App {
        let all = theme::builtins();
        let want = cfg["theme"].as_str().unwrap_or("").to_string();
        let theme = all.iter().find(|t| t.name == want).cloned().or_else(|| Theme::from_json(&cfg["themeColors"], &want)).unwrap_or_else(|| all[0].clone());
        let mut a = App {
            host, root: root.clone(), grid: Grid::default(), cursor: None, docs: vec![], tab: 0, focus: Focus::Editor,
            tree: vec![], tree_sel: 0, tree_top: 0, expanded: HashSet::from([root]), side: cfg["sidebar"].as_bool().unwrap_or(true) && w >= 72,
            side_w: 30, term_open: false, term_h: 0, terms: vec![], term_tab: 0, term_next: 1, overlay: None, find: None, comp: None,
            theme, exts: vec![], exts_ready: false, want_theme: want, scripts: None, snips: HashMap::new(), files: vec![], indexed: false,
            grep: (0, vec![]), store: (0, Ok(vec![])), installing: false, git: HashMap::new(), git_dirs: HashSet::new(), branch: String::new(), hits: vec![], toast: None, quit: false,
            nerd: cfg["nerdFont"].as_bool().unwrap_or(false), boot: None, clip: String::new(), js: Default::default(), follow_cd: cfg["followTerminal"].as_bool().unwrap_or(true), now: 0, click: (0, 0, 0, 0), drag: None, term_dirty: false,
        };
        a.grid.resize(w, h);
        if a.side {
            a.rebuild_tree();
        }
        a
    }
    /// Lo que no hace falta para el primer cuadro se carga después de pintarlo.
    pub fn after_first_frame(&mut self) {
        self.host.exts();
        self.host.git(&self.root);
    }
    fn save_cfg(&self) {
        let v = json!({ "theme": self.theme.name, "themeColors": self.theme.to_json(), "nerdFont": self.nerd, "sidebar": self.side, "followTerminal": self.follow_cd });
        self.host.save_config(&serde_json::to_string_pretty(&v).unwrap_or_default());
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), false));
    }
    pub fn err(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), true));
    }
    pub fn doc(&mut self) -> Option<&mut Doc> {
        self.docs.get_mut(self.tab)
    }
    pub fn narrow(&self) -> bool {
        self.grid.w < 72
    }
    pub fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    // ---- explorador ----
    pub fn rebuild_tree(&mut self) {
        let keep = self.tree.get(self.tree_sel).map(|n| n.path.clone());
        let mut out = vec![];
        let root = self.root.clone();
        self.add_nodes(&root, 0, &mut out);
        self.tree = out;
        if let Some(i) = keep.and_then(|k| self.tree.iter().position(|n| n.path == k)) {
            self.tree_sel = i;
        }
        self.tree_sel = self.tree_sel.min(self.tree.len().saturating_sub(1));
    }
    fn add_nodes(&self, dir: &Path, depth: usize, out: &mut Vec<Node>) {
        let mut v = self.host.list(dir).unwrap_or_default();
        v.retain(|(n, _)| n != ".git" && n != ".DS_Store");
        v.sort_by_cached_key(|(n, d)| (!d, n.to_lowercase()));
        for (name, is_dir) in v {
            let path = dir.join(&name);
            let open = is_dir && self.expanded.contains(&path);
            out.push(Node { path: path.clone(), name, dir: is_dir, depth, open });
            if open {
                self.add_nodes(&path, depth + 1, out);
            }
        }
    }
    fn reveal(&mut self, p: &Path) {
        let mut d = p.parent();
        while let Some(x) = d {
            if !x.starts_with(&self.root) {
                break;
            }
            self.expanded.insert(x.into());
            d = x.parent();
        }
        if self.side {
            self.rebuild_tree();
            if let Some(i) = self.tree.iter().position(|n| n.path == p) {
                self.tree_sel = i;
            }
        }
    }
    /// Arma el explorador con el archivo abierto ya seleccionado.
    fn show_active(&mut self) {
        match self.docs.get(self.tab).and_then(|d| d.path.clone()) {
            Some(p) => self.reveal(&p),
            None => self.rebuild_tree(),
        }
    }
    fn toggle_dir(&mut self, i: usize) {
        let p = self.tree[i].path.clone();
        if !self.expanded.remove(&p) {
            self.expanded.insert(p);
        }
        self.rebuild_tree();
    }
    fn activate(&mut self, i: usize) {
        let Some(n) = self.tree.get(i) else { return };
        self.tree_sel = i;
        if n.dir {
            self.toggle_dir(i);
        } else {
            let p = n.path.clone();
            self.open(&p, None);
        }
    }
    /// Carpeta donde se crearía algo nuevo.
    fn here(&self) -> PathBuf {
        match self.tree.get(self.tree_sel) {
            Some(n) if n.dir => n.path.clone(),
            Some(n) => n.path.parent().unwrap_or(&self.root).into(),
            None => self.root.clone(),
        }
    }
    pub fn refresh(&mut self) {
        if self.side {
            self.rebuild_tree();
        }
        self.host.git(&self.root);
        self.check_disk();
    }
    /// Si en la terminal se cambió de carpeta con `cd`, el explorador va detrás.
    pub fn follow_term(&mut self) {
        if !self.follow_cd || !self.term_open {
            return;
        }
        let Some(d) = self.terms.get(self.term_tab).and_then(|t| t.cwd()) else { return };
        if d != self.root && !self.host.same(&d, &self.root) && self.host.is_dir(&d) {
            self.set_root(d);
        }
    }
    /// Cambia la carpeta del editor. Los archivos abiertos se quedan como están.
    pub fn set_root(&mut self, d: PathBuf) {
        self.expanded.insert(d.clone());
        self.root = d;
        (self.tree_sel, self.tree_top) = (0, 0);
        self.tree.clear();
        if self.side {
            self.rebuild_tree();
        }
        self.git.clear();
        self.git_dirs.clear();
        self.branch.clear();
        self.files.clear();
        self.indexed = false;
        self.host.git(&self.root);
        if matches!(&self.overlay, Some(Overlay::Pal(Pal { mode: Mode::Any, .. }))) {
            self.host.index(&self.root);
            self.filter(false);
        }
        self.js_root();
    }
    /// Trae los cambios hechos por fuera en archivos que aquí no se han tocado.
    pub fn check_disk(&mut self) {
        for i in 0..self.docs.len() {
            let Some(p) = self.docs[i].path.clone() else { continue };
            let m = self.host.mtime(&p);
            if m.is_some() && m != self.docs[i].mtime && !self.docs[i].dirty() {
                self.reload(i);
            }
        }
    }
    fn reload(&mut self, i: usize) {
        let Some(p) = self.docs[i].path.clone() else { return };
        let Ok(s) = self.host.read(&p).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())) else { return };
        let new = Doc::new(Some(p.clone()), &s);
        let d = &mut self.docs[i];
        let cur = d.cur;
        d.crlf = new.crlf;
        d.bom = new.bom;
        if d.text() != new.text() {
            d.group(|d| d.replace(Pos::default(), d.end(), &new.text()));
            d.cur = d.clamp(cur);
        }
        d.mtime = self.host.mtime(&p);
        d.mark_saved();
    }

    // ---- archivos ----
    pub fn open(&mut self, p: &Path, at: Option<Pos>) -> bool {
        let i = match self.docs.iter().position(|d| d.path.as_deref() == Some(p)) {
            Some(i) => i,
            None => {
                let b = match self.host.read(p) {
                    Ok(b) => b,
                    Err(e) => {
                        self.err(format!("No pude abrir {}: {e}", self.rel(p)));
                        return false;
                    }
                };
                if b.iter().take(8000).any(|c| *c == 0) {
                    self.err(format!("{} es un archivo binario, no lo abro como texto", self.rel(p)));
                    return false;
                }
                let Ok(s) = String::from_utf8(b) else {
                    self.err(format!("{} no está en UTF-8; no lo abro para no dañarlo", self.rel(p)));
                    return false;
                };
                let mut d = Doc::new(Some(p.into()), &s);
                d.mtime = self.host.mtime(p);
                let i = if self.docs.is_empty() { 0 } else { self.tab + 1 };
                self.docs.insert(i, d);
                i
            }
        };
        self.go_tab(i);
        self.reveal(p);
        if let Some(at) = at {
            let d = &mut self.docs[i];
            d.go(at, false);
            d.top = d.cur.l.saturating_sub(8);
        }
        if self.narrow() {
            self.side = false;
        }
        true
    }
    pub fn go_tab(&mut self, i: usize) {
        if i < self.docs.len() {
            self.tab = i;
            self.focus = Focus::Editor;
            self.comp = None;
            self.docs[i].follow = true;
        }
    }
    fn close_tab(&mut self, i: usize, force: bool) {
        let Some(d) = self.docs.get(i) else { return };
        if d.dirty() && !force {
            self.tab = i;
            let text = format!("{} tiene cambios sin guardar.", d.name());
            self.confirm("Cerrar archivo", text, vec![("Guardar", Yes::SaveClose(i)), ("Descartar cambios", Yes::DropClose(i)), ("Cancelar", Yes::No)]);
            return;
        }
        self.docs.remove(i);
        self.comp = None;
        if self.tab > i || self.tab >= self.docs.len() {
            self.tab = self.tab.saturating_sub(1);
        }
    }
    fn confirm(&mut self, title: &str, text: String, opts: Vec<(&str, Yes)>) {
        self.overlay = Some(Overlay::Confirm { title: title.into(), text, opts: opts.into_iter().map(|(a, b)| (a.into(), b)).collect(), sel: 0 });
    }
    pub fn prompt(&mut self, title: &str, hint: &str, s: &str, ask: Ask) {
        self.overlay = Some(Overlay::Prompt { title: title.into(), hint: hint.into(), input: Input::new(s), ask });
    }
    pub fn save(&mut self, i: usize, force: bool) -> bool {
        let Some(d) = self.docs.get(i) else { return false };
        let Some(p) = d.path.clone() else {
            self.tab = i;
            self.prompt("Guardar como", "Ruta desde la carpeta del proyecto", "", Ask::SaveAs(i));
            return false;
        };
        let disk = self.host.mtime(&p);
        if !force && disk.is_some() && disk != d.mtime {
            self.tab = i;
            let text = format!("{} cambió en el disco desde que lo abriste.", d.name());
            self.confirm("El archivo cambió por fuera", text, vec![("Cancelar", Yes::No), ("Guardar mi versión", Yes::Overwrite(i)), ("Traer la del disco", Yes::Reload(i))]);
            return false;
        }
        let hooks: Vec<Ext> = self.exts.iter().filter(|x| x.on_save).cloned().collect();
        for x in hooks {
            self.script(&x, "on_save", i);
        }
        let b = self.docs[i].bytes();
        if let Err(e) = self.host.write(&p, &b) {
            self.err(format!("No se guardó {}: {e}", self.rel(&p)));
            return false;
        }
        let m = self.host.mtime(&p);
        let d = &mut self.docs[i];
        d.mtime = m;
        d.mark_saved();
        if disk.is_none() {
            self.reveal(&p);
        }
        self.host.git(&self.root);
        self.js_saved(&p);
        if !matches!(self.toast, Some((_, true))) {
            self.say(format!("Guardado {}", self.rel(&p)));
        }
        true
    }
    fn answer(&mut self, ask: Ask, s: &str) {
        if let Ask::Js(rid) = ask {
            return self.js_reply(rid, json!(s));
        }
        let s = s.trim();
        if s.is_empty() {
            return;
        }
        match ask {
            Ask::Js(_) => {}
            Ask::SaveAs(i) => {
                let p = self.root.join(s);
                if self.host.exists(&p) {
                    self.err(format!("Ya existe {s}; elige otro nombre"));
                    return;
                }
                if let Some(d) = p.parent() {
                    let _ = self.host.mkdir(d);
                }
                if let Some(d) = self.docs.get_mut(i) {
                    let old = d.path.replace(p);
                    if self.save(i, true) {
                        self.docs[i].refresh_lang();
                    } else {
                        self.docs[i].path = old;
                    }
                }
            }
            Ask::NewFile(dir) => {
                let p = dir.join(s.trim_end_matches('/'));
                if self.host.exists(&p) {
                    self.err(format!("Ya existe {}", self.rel(&p)));
                    return;
                }
                let r = if s.ends_with('/') {
                    self.host.mkdir(&p)
                } else {
                    p.parent().map(|d| self.host.mkdir(d)).unwrap_or(Ok(())).and_then(|_| self.host.write(&p, b""))
                };
                match r {
                    Err(e) => self.err(format!("No se pudo crear: {e}")),
                    Ok(()) if s.ends_with('/') => self.reveal(&p),
                    Ok(()) => {
                        self.open(&p, None);
                    }
                }
                self.host.git(&self.root);
            }
            Ask::Rename(from) => {
                let to = self.root.join(s);
                if to == from {
                    return;
                }
                if self.host.exists(&to) {
                    self.err(format!("Ya existe {s}"));
                    return;
                }
                if let Some(d) = to.parent() {
                    let _ = self.host.mkdir(d);
                }
                if let Err(e) = self.host.rename(&from, &to) {
                    self.err(format!("No se pudo renombrar: {e}"));
                    return;
                }
                for d in &mut self.docs {
                    if let Some(r) = d.path.as_ref().and_then(|p| p.strip_prefix(&from).ok()).map(|r| r.to_path_buf()) {
                        d.path = Some(if r.as_os_str().is_empty() { to.clone() } else { to.join(r) });
                        d.refresh_lang();
                    }
                }
                self.reveal(&to);
                self.host.git(&self.root);
            }
        }
    }
    fn yes(&mut self, y: Yes) {
        match y {
            Yes::No => {}
            Yes::Js(rid, i) => self.js_reply(rid, json!(i)),
            Yes::SaveClose(i) => {
                if self.save(i, false) {
                    self.close_tab(i, true);
                }
            }
            Yes::DropClose(i) => self.close_tab(i, true),
            Yes::Overwrite(i) => {
                self.save(i, true);
            }
            Yes::Reload(i) => self.reload(i),
            Yes::Quit => self.quit = true,
            Yes::SaveQuit => {
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty() && !self.save(i, false) {
                        return;
                    }
                }
                self.quit = true;
            }
            Yes::Connect => match self.host.connect_claude() {
                Ok(()) => self.say("Conectado. Los porcentajes aparecen cuando Claude Code responda de nuevo"),
                Err(e) => self.err(format!("No se conectó: {e}")),
            },
            Yes::Uninstall(d) => match self.host.uninstall(&d) {
                Ok(()) => self.say("Extensión quitada"),
                Err(e) => self.err(format!("No se quitó: {e}")),
            },
            Yes::Delete(p) => {
                if let Err(e) = self.host.remove(&p) {
                    self.err(format!("No se pudo borrar: {e}"));
                }
                // Los archivos con cambios se quedan abiertos para no perderlos.
                let cur = self.docs.get(self.tab).and_then(|d| d.path.clone());
                self.docs.retain(|d| d.dirty() || !d.path.as_ref().map(|x| x.starts_with(&p)).unwrap_or(false));
                self.tab = self.docs.iter().position(|d| d.path == cur).unwrap_or(0);
                self.refresh();
            }
        }
    }

    // ---- terminal ----
    fn new_term(&mut self) {
        let was = self.term_open;
        self.term_open = true;
        let r = self.layout().term;
        let (w, h) = (r.w.max(10) as u16, r.h.saturating_sub(1).max(2) as u16);
        let id = self.term_next;
        match self.host.shell(id, &self.root, w, h) {
            Ok(s) => {
                self.term_next += 1;
                self.terms.push(Term::new(id, s, w, h));
                self.term_tab = self.terms.len() - 1;
                self.focus = Focus::Term;
            }
            Err(e) => {
                self.term_open = was && !self.terms.is_empty();
                self.err(format!("No pude abrir la terminal: {e}"));
            }
        }
    }
    fn close_term(&mut self, i: usize) {
        if i < self.terms.len() {
            self.terms.remove(i);
            self.term_tab = self.term_tab.min(self.terms.len().saturating_sub(1));
            if self.terms.is_empty() {
                self.term_open = false;
                if self.focus == Focus::Term {
                    self.focus = Focus::Editor;
                }
            }
        }
    }

    // ---- mensajes de otros hilos ----
    pub fn msg(&mut self, m: Msg) {
        match m {
            Msg::Term(id, b) => {
                if let Some(t) = self.terms.iter_mut().find(|t| t.id == id) {
                    t.output(&b);
                    self.term_dirty = true;
                }
            }
            Msg::TermExit(id) => {
                if let Some(i) = self.terms.iter().position(|t| t.id == id) {
                    self.close_term(i);
                }
                self.term_dirty = true;
            }
            Msg::Js(g, v) => self.js_msg(g, v),
            Msg::JsEnd(g) => self.js_end(g),
            Msg::Git(b, v) => {
                self.branch = b;
                self.git_dirs.clear();
                for (p, _) in &v {
                    let mut d = p.parent();
                    while let Some(x) = d.filter(|x| x.starts_with(&self.root)) {
                        self.git_dirs.insert(x.into());
                        d = x.parent();
                    }
                }
                self.git = v.into_iter().collect();
            }
            Msg::Index(v) => {
                self.files = v;
                self.indexed = true;
                self.filter(false);
            }
            Msg::Found(id, v) => {
                if id == self.grep.0 {
                    self.grep.1 = v;
                    self.filter(false);
                }
            }
            Msg::Usage(v, c) => {
                if let Some(Overlay::Usage { lines, connect, .. }) = &mut self.overlay {
                    (*lines, *connect) = (Some(v), c);
                }
            }
            Msg::Store(id, r) => {
                if id == self.store.0 {
                    self.store.1 = r;
                    self.filter(false);
                }
            }
            Msg::Installed(r) => {
                self.installing = false;
                match r {
                    Err(e) => self.err(format!("No se instaló: {e}")),
                    Ok((id, s)) => {
                        // Si trae temas, se abre la lista para probarlos de una vez.
                        let title = self.exts.iter().find(|x| !x.themes.is_empty() && matches!(&x.src, ext::Src::Dir(d) if d.ends_with(&id))).map(|x| x.themes[0].0.clone());
                        self.filter(false);
                        if let (Some(t), true) = (title, matches!(self.overlay, None | Some(Overlay::Pal(Pal { mode: Mode::Store, .. })))) {
                            self.palette("", Mode::Themes);
                            if let Some(Overlay::Pal(p)) = &mut self.overlay {
                                p.sel = p.items.iter().position(|i| i.label == t).unwrap_or(0);
                            }
                            self.preview();
                        }
                        self.say(format!("Instalada {s}"));
                    }
                }
            }
            Msg::Exts(v) => {
                self.exts = v;
                self.exts_ready = true;
                self.snips.clear();
                crate::lang::clear_extra();
                crate::tm::reset();
                for x in &self.exts {
                    x.register_langs();
                }
                self.docs.iter_mut().for_each(Doc::refresh_lang);
                self.js_start(false);
                // Si el tema venía de una extensión, tomar su versión más nueva.
                if !self.want_theme.is_empty() && !theme::builtins().iter().any(|t| t.name == self.want_theme) {
                    let w = self.want_theme.clone();
                    if let Some(t) = self.exts.iter().find_map(|x| x.themes.iter().position(|t| t.0 == w).and_then(|i| x.theme(i))) {
                        self.theme = t;
                    }
                }
            }
        }
    }

    // ---- paleta ----
    fn palette(&mut self, s: &str, mode: Mode) {
        self.comp = None;
        self.overlay = Some(Overlay::Pal(Pal { input: Input::new(s), sel: 0, top: 0, items: vec![], mode, busy: false, title: String::new(), all: vec![] }));
        if mode == Mode::Any {
            self.host.index(&self.root);
        }
        self.filter(true);
    }
    /// Lista con las opciones que puso una extensión.
    pub fn ask_list(&mut self, title: String, all: Vec<(String, String)>) {
        self.overlay = Some(Overlay::Pal(Pal { input: Input::new(""), sel: 0, top: 0, items: vec![], mode: Mode::Ask, busy: false, title, all }));
        self.filter(true);
    }
    fn filter(&mut self, typed: bool) {
        let Some(Overlay::Pal(p)) = &self.overlay else { return };
        let (q, mode) = (p.input.s.clone(), p.mode);
        let mut busy = false;
        let mut items: Vec<Item> = vec![];
        let none = |label: &str| Item { icon: None, label: label.into(), detail: String::new(), hits: vec![], act: Do::None };
        if mode == Mode::Ask {
            for (i, (a, b)) in p.all.iter().enumerate() {
                if let Some((_, hits)) = fuzzy(&q, a) {
                    items.push(Item { icon: None, label: a.clone(), detail: b.clone(), hits, act: Do::Reply(i) });
                }
            }
            if items.is_empty() {
                items.push(none("Ninguna coincide"));
            }
        } else if mode == Mode::Store {
            if typed {
                self.store.0 += 1;
                self.host.store(&q, self.store.0);
                busy = true;
            } else {
                match &self.store.1 {
                    Err(e) => items.push(none(&format!("No se pudo buscar: {e}"))),
                    Ok(v) if v.is_empty() => items.push(none("La tienda no tiene nada con ese nombre")),
                    Ok(v) => {
                        for x in v {
                            let have = self.exts.iter().any(|e| matches!(&e.src, ext::Src::Dir(d) if d.file_name().map(|n| n.to_string_lossy() == x.id.to_lowercase()).unwrap_or(false)));
                            let n = match x.downloads {
                                n if n >= 1_000_000 => format!("{:.1} M", n as f64 / 1e6),
                                n if n >= 1000 => format!("{} mil", n / 1000),
                                n => n.to_string(),
                            };
                            let title = if have { format!("✓ {}", x.title) } else { x.title.clone() };
                            let label = if x.desc.is_empty() { title.clone() } else { format!("{title}  {}", x.desc) };
                            items.push(Item { icon: None, label, detail: format!("{}  ↓{n}", x.id.split('.').next().unwrap_or("")), hits: (0..title.chars().count()).collect(), act: Do::Install(x.id.clone()) });
                        }
                    }
                }
            }
        } else if mode == Mode::Exts {
            for x in &self.exts {
                if let Some((_, hits)) = fuzzy(&q, &x.title) {
                    let act = match &x.src {
                        ext::Src::Dir(d) => Do::Remove(d.clone(), x.title.clone()),
                        _ => Do::None,
                    };
                    items.push(Item { icon: Some(icons::file("a.rhai")), label: x.title.clone(), detail: x.summary(), hits, act });
                }
            }
            if items.is_empty() {
                items.push(none(if self.exts_ready { "Ninguna coincide" } else { "Todavía están cargando" }));
            }
        } else if mode == Mode::Themes {
            for (i, (name, from)) in self.theme_list().into_iter().enumerate() {
                if let Some((_, hits)) = fuzzy(&q, &name) {
                    items.push(Item { icon: None, label: name, detail: from, hits, act: Do::Theme(i) });
                }
            }
        } else if let Some(q) = q.strip_prefix('>') {
            let mut v: Vec<(i32, Item)> = vec![];
            let q = q.trim();
            for c in COMMANDS {
                if let Some((s, hits)) = fuzzy(q, c.title) {
                    v.push((s, Item { icon: None, label: c.title.into(), detail: c.keys.into(), hits, act: Do::Cmd(c.id.into()) }));
                }
            }
            for (id, title) in &self.js.commands {
                if let Some((s, hits)) = fuzzy(q, title) {
                    v.push((s, Item { icon: Some(icons::file("a.js")), label: title.clone(), detail: "extensión".into(), hits, act: Do::Cmd(id.clone()) }));
                }
            }
            for x in &self.exts {
                for (id, title) in &x.commands {
                    if let Some((s, hits)) = fuzzy(q, title) {
                        let key = x.keys.iter().find(|k| k.2 == *id).map(|k| k.1.to_uppercase()).unwrap_or_else(|| x.title.clone());
                        v.push((s, Item { icon: Some(icons::file("a.rhai")), label: title.clone(), detail: key, hits, act: Do::Cmd(id.clone()) }));
                    }
                }
            }
            v.sort_by_key(|x| -x.0);
            items = v.into_iter().map(|x| x.1).collect();
        } else if let Some(q) = q.strip_prefix('#') {
            let q = q.trim_start();
            if typed {
                self.grep.0 += 1;
                self.grep.1.clear();
                if q.chars().count() >= 2 {
                    busy = true;
                    self.host.search(&self.root, q, self.grep.0);
                }
            }
            for h in &self.grep.1 {
                let t = h.text.trim_start();
                let m = doc::matches(&h.text, q).first().copied().unwrap_or((0, 0));
                let cut = h.text.len() - t.len();
                let hits = t.char_indices().enumerate().filter(|(_, (b, _))| *b + cut >= m.0 && *b + cut < m.1).map(|(i, _)| i).collect();
                items.push(Item {
                    icon: Some(icons::file(&h.path.to_string_lossy())),
                    label: t.into(),
                    detail: format!("{}:{}", self.rel(&h.path), h.line + 1),
                    hits,
                    act: Do::Open(h.path.clone(), Some(Pos { l: h.line, c: m.0 })),
                });
            }
            if items.is_empty() && !busy {
                items.push(none(if q.chars().count() < 2 { "Escribe al menos dos letras" } else { "Sin resultados" }));
            }
        } else if let Some(q) = q.strip_prefix('!') {
            items = self.diag_items(q.trim());
            if items.is_empty() {
                items.push(none(if self.js.on() { "Sin problemas a la vista" } else { "Los problemas los encuentran las extensiones: Alt+X abre la tienda" }));
            }
        } else if let Some(q) = q.strip_prefix(':') {
            let total = self.docs.get(self.tab).map(|d| d.lines.len()).unwrap_or(0);
            match q.trim().parse::<usize>() {
                Ok(n) if n > 0 && total > 0 => items.push(Item { act: Do::Goto(Pos { l: n.min(total) - 1, c: 0 }), ..none(&format!("Ir a la línea {}", n.min(total))) }),
                _ => items.push(none(&format!("Escribe un número de 1 a {total}"))),
            }
        } else if let Some(q) = q.strip_prefix('@') {
            if let Some(d) = self.docs.get_mut(self.tab) {
                for l in 0..d.lines.len().min(100_000) {
                    let st = d.state_at(l);
                    let sp = crate::lang::line(&d.lang, &d.lines[l], st).0;
                    if let Some(s) = crate::lang::symbol(&d.lang, &d.lines[l], &sp) {
                        if let Some((_, hits)) = fuzzy(q, &s) {
                            items.push(Item { icon: None, label: s, detail: format!("línea {}", l + 1), hits, act: Do::Goto(Pos { l, c: 0 }) });
                        }
                    }
                }
            }
            if items.is_empty() {
                items.push(none("No hay funciones ni clases con ese nombre"));
            }
        } else {
            let mut v: Vec<(i32, String, PathBuf, Vec<usize>)> = vec![];
            for p in &self.files {
                let r = self.rel(p);
                if let Some((s, h)) = fuzzy(&q, &r) {
                    let open = self.docs.iter().any(|d| d.path.as_ref() == Some(p));
                    v.push((s + if open { 6 } else { 0 }, r, p.clone(), h));
                }
            }
            v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())).then(a.1.cmp(&b.1)));
            v.truncate(200);
            for (_, r, p, hits) in v {
                let cut = r.rfind('/').map(|i| i + 1).unwrap_or(0);
                let n = r[..cut].chars().count();
                items.push(Item {
                    icon: Some(icons::file(&r)),
                    label: r[cut..].into(),
                    detail: r[..cut].trim_end_matches('/').into(),
                    hits: hits.into_iter().filter_map(|h| h.checked_sub(n)).collect(),
                    act: Do::Open(p, None),
                });
            }
            busy = !self.indexed;
            if items.is_empty() && self.indexed {
                items.push(none("Ningún archivo coincide"));
            }
        }
        if let Some(Overlay::Pal(p)) = &mut self.overlay {
            if typed {
                p.sel = 0;
                p.top = 0;
            }
            p.items = items;
            p.sel = p.sel.min(p.items.len().saturating_sub(1));
            p.busy = busy;
        }
    }
    pub fn theme_list(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = theme::builtins().into_iter().map(|t| (t.name, "incluido".into())).collect();
        for x in &self.exts {
            v.extend(x.themes.iter().map(|t| (t.0.clone(), x.title.clone())));
        }
        v
    }
    fn theme_at(&self, i: usize) -> Option<Theme> {
        let b = theme::builtins();
        if i < b.len() {
            return b.into_iter().nth(i);
        }
        let mut i = i - b.len();
        for x in &self.exts {
            if i < x.themes.len() {
                return x.theme(i);
            }
            i -= x.themes.len();
        }
        None
    }
    /// El tema se ve mientras se recorre la lista.
    fn preview(&mut self) {
        if let Some(Overlay::Pal(Pal { mode: Mode::Themes, items, sel, .. })) = &self.overlay {
            if let Some(Do::Theme(i)) = items.get(*sel).map(|x| x.act.clone()) {
                match self.theme_at(i) {
                    Some(t) => self.theme = t,
                    None => self.err("No pude leer ese tema"),
                }
            }
        }
    }
    fn accept(&mut self) {
        let Some(Overlay::Pal(p)) = &self.overlay else { return };
        let Some(act) = p.items.get(p.sel).map(|i| i.act.clone()) else { return };
        if matches!(act, Do::None) {
            return;
        }
        self.overlay = None;
        match act {
            Do::Open(p, at) => {
                self.open(&p, at);
            }
            Do::Goto(p) => {
                if let Some(d) = self.doc() {
                    d.go(p, false);
                    d.top = p.l.saturating_sub(8);
                }
                self.focus = Focus::Editor;
            }
            Do::Cmd(id) => self.run(&id),
            Do::Reply(i) => {
                if let Some(rid) = self.js.asking {
                    self.js_reply(rid, json!(i));
                }
            }
            Do::Theme(i) => {
                if let Some(t) = self.theme_at(i) {
                    self.want_theme = t.name.clone();
                    self.theme = t;
                    self.save_cfg();
                }
            }
            Do::Install(id) => {
                if !self.installing {
                    self.installing = true;
                    self.host.install(&id);
                    self.say(format!("Instalando {id}…"));
                }
            }
            Do::Remove(d, name) => self.confirm("Quitar extensión", format!("¿Quitar {name}? Puedes volver a instalarla desde la tienda."), vec![("Cancelar", Yes::No), ("Quitar", Yes::Uninstall(d))]),
            Do::None => {}
        }
    }

    // ---- extensiones ----
    fn script(&mut self, x: &Ext, func: &str, i: usize) {
        let mut ctx = Ctx { root: self.root.to_string_lossy().into(), ..Default::default() };
        if let Some(d) = self.docs.get(i) {
            ctx.text = d.text();
            ctx.sel = d.sel_text();
            ctx.file = d.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            ctx.lang = d.lang.id.clone();
            ctx.line = d.cur.l as i64 + 1;
        }
        let r = self.scripts.get_or_insert_with(Scripts::new).run(x, func, ctx);
        let acts = match r {
            Ok(a) => a,
            Err(e) => {
                self.err(format!("{}: {e}", x.title));
                return;
            }
        };
        for a in acts {
            match a {
                Act::SetText(t) => {
                    if let Some(d) = self.docs.get_mut(i) {
                        if d.text() != t {
                            let cur = d.cur;
                            d.group(|d| d.replace(Pos::default(), d.end(), &t));
                            d.cur = d.clamp(cur);
                        }
                    }
                }
                Act::Replace(t) => {
                    if let Some(d) = self.docs.get_mut(i) {
                        d.group(|d| d.insert(&t));
                    }
                }
                Act::Msg(s) => self.say(s),
                Act::Open(p) => {
                    let p = self.root.join(p);
                    self.open(&p, None);
                }
                Act::Cmd(id) => {
                    // Un script no puede llamar a otro: evita ciclos sin fin.
                    if COMMANDS.iter().any(|c| c.id == id) {
                        self.run(&id);
                        if self.overlay.is_some() {
                            return;
                        }
                    }
                }
                Act::Term(cmd) => self.term_send(&format!("{}\r", cmd.replace(['\n', '\r'], " "))),
            }
        }
    }
    /// Escribe algo en la terminal integrada, abriéndola si hace falta.
    pub fn term_send(&mut self, s: &str) {
        if self.terms.is_empty() {
            self.new_term();
        }
        self.term_open = true;
        self.focus = Focus::Term;
        if let Some(t) = self.terms.get_mut(self.term_tab) {
            t.send(s);
        }
    }
    fn load_snips(&mut self, lang: &str) {
        if self.snips.contains_key(lang) || !self.exts_ready {
            return;
        }
        let mut v: Vec<Snip> = vec![];
        for x in &self.exts {
            for (l, f) in &x.snippets {
                if l == lang {
                    v.extend(x.load(f).map(|s| ext::snippets(&s, lang)).unwrap_or_default());
                }
            }
        }
        self.snips.insert(lang.into(), v);
    }
    pub fn insert_snip(&mut self, from: Pos, s: &Snip) {
        let Some(d) = self.docs.get_mut(self.tab) else { return };
        let line = &d.lines[from.l];
        let ind: String = line[..line.len() - line.trim_start().len()].into();
        let body = s.body.replace('\t', &d.indent).replace('\n', &format!("\n{ind}"));
        let (t, a, b) = ext::expand(&body);
        let cur = d.cur;
        d.group(|d| d.replace(from, cur, &t));
        let at = |n: usize| {
            let p = &t[..n];
            match p.rfind('\n') {
                None => Pos { l: from.l, c: from.c + n },
                Some(i) => Pos { l: from.l + p.matches('\n').count(), c: n - i - 1 },
            }
        };
        d.go(at(a), false);
        if b > a {
            d.go(at(b), true);
        }
    }
    fn word_before(&self) -> Option<(Pos, String)> {
        let d = self.docs.get(self.tab)?;
        let s = &d.lines[d.cur.l][..d.cur.c];
        let n = s.trim_end_matches(doc::is_word).len();
        (n < s.len()).then(|| (Pos { l: d.cur.l, c: n }, s[n..].to_string()))
    }
    /// Junta lo que proponen las extensiones con los snippets y las palabras del archivo.
    pub fn suggest(&mut self) {
        self.comp = None;
        let Some(cur) = self.docs.get(self.tab).map(|d| d.cur) else { return };
        let mut items: Vec<CompItem> = self.js_offers().into_iter().map(|o| CompItem { label: o.label.clone(), kind: o.kind.clone(), put: Put::Ext(o) }).collect();
        let own = self.suggest_own();
        // Si una extensión conoce el lenguaje, adivinar palabras solo estorba.
        let know = !items.is_empty();
        items.extend(own.into_iter().filter(|x| !know || matches!(x.put, Put::Snip(_))));
        if !items.is_empty() {
            let from = self.word_before().map(|w| w.0).unwrap_or(cur);
            self.comp = Some(Comp { from, items, sel: 0, touched: false });
        }
    }
    fn suggest_own(&mut self) -> Vec<CompItem> {
        let Some((_, w)) = self.word_before() else { return vec![] };
        let Some(lang) = self.docs.get(self.tab).map(|d| d.lang.clone()) else { return vec![] };
        use crate::lang::Mode as M;
        if w.chars().count() < 2 || w.starts_with(|c: char| c.is_ascii_digit()) || matches!(lang.mode, M::Plain | M::Markdown | M::Diff | M::Json) {
            return vec![];
        }
        self.load_snips(&lang.id);
        let low = w.to_lowercase();
        let fits = |s: &str| s != w && s.to_lowercase().starts_with(&low);
        let mut items: Vec<CompItem> = vec![];
        for s in self.snips.get(&lang.id).into_iter().flatten() {
            if s.prefix.to_lowercase().starts_with(&low) {
                items.push(CompItem { label: s.prefix.clone(), kind: "snippet".into(), put: Put::Snip(s.clone()) });
            }
        }
        items.truncate(4);
        let d = &self.docs[self.tab];
        let mut count: HashMap<&str, usize> = HashMap::new();
        let a = d.cur.l.saturating_sub(3000);
        for l in d.lines.iter().skip(a).take(6000).filter(|l| l.len() < 5000) {
            for x in l.split(|c: char| !doc::is_word(c)) {
                if x.len() > 2 && fits(x) {
                    *count.entry(x).or_default() += 1;
                }
            }
        }
        let mut ws: Vec<(&str, usize)> = count.into_iter().collect();
        ws.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        items.extend(ws.iter().take(8).map(|x| CompItem { label: x.0.to_string(), kind: "en el archivo".into(), put: Put::Word }));
        let mut kw: Vec<&String> = lang.words().filter(|k| fits(k) && !ws.iter().any(|x| x.0 == k.as_str())).collect();
        kw.sort();
        items.extend(kw.into_iter().map(|k| CompItem { label: k.clone(), kind: "palabra clave".into(), put: Put::Word }));
        items.truncate(8);
        items
    }
    fn take_comp(&mut self) {
        let Some(c) = self.comp.take() else { return };
        let CompItem { label: w, put, .. } = c.items[c.sel].clone();
        match put {
            Put::Snip(s) => self.insert_snip(c.from, &s),
            Put::Ext(o) => self.js_take(&o),
            Put::Word => {
                if let Some(d) = self.doc() {
                    let cur = d.cur;
                    d.replace(c.from, cur, &w);
                }
            }
        }
    }

    // ---- comandos ----
    pub fn run(&mut self, id: &str) {
        self.comp = None;
        match id {
            "files" => self.palette("", Mode::Any),
            "commands" => self.palette(">", Mode::Any),
            "grep" => {
                let s = self.doc().map(|d| d.sel_text()).filter(|s| !s.contains('\n')).unwrap_or_default();
                self.palette(&format!("#{s}"), Mode::Any)
            }
            "symbols" => self.palette("@", Mode::Any),
            "line" => self.palette(":", Mode::Any),
            "theme" => {
                self.palette("", Mode::Themes);
                let now = self.theme.name.clone();
                if let Some(Overlay::Pal(p)) = &mut self.overlay {
                    p.sel = p.items.iter().position(|i| i.label == now).unwrap_or(0);
                }
            }
            "save" => {
                self.save(self.tab, false);
            }
            "save-as" if !self.docs.is_empty() => {
                let s = self.docs[self.tab].path.clone().map(|p| self.rel(&p)).unwrap_or_default();
                self.prompt("Guardar como", "Ruta desde la carpeta del proyecto", &s, Ask::SaveAs(self.tab));
            }
            "new" => {
                let i = if self.docs.is_empty() { 0 } else { self.tab + 1 };
                self.docs.insert(i, Doc::new(None, ""));
                self.go_tab(i);
            }
            "new-file" => {
                let h = self.here();
                let r = self.rel(&h);
                let hint = format!("Se crea en {}/. Termina en / para crear una carpeta", if r.is_empty() { ".".into() } else { r });
                self.prompt("Crear", &hint, "", Ask::NewFile(h));
            }
            "rename" => {
                let p = if self.focus == Focus::Editor { self.docs.get(self.tab).and_then(|d| d.path.clone()) } else { self.tree.get(self.tree_sel).map(|n| n.path.clone()) };
                if let Some(p) = p {
                    let r = self.rel(&p);
                    self.prompt("Renombrar o mover", "Ruta desde la carpeta del proyecto", &r, Ask::Rename(p));
                }
            }
            "delete" => {
                if let Some(n) = self.tree.get(self.tree_sel) {
                    let (p, what) = (n.path.clone(), if n.dir { "la carpeta y todo lo que tiene" } else { "el archivo" });
                    let text = format!("Se borra {what}: {}. No pasa por la papelera.", self.rel(&p));
                    self.confirm("Borrar", text, vec![("Cancelar", Yes::No), ("Borrar", Yes::Delete(p))]);
                }
            }
            "close" => self.close_tab(self.tab, false),
            "next" if !self.docs.is_empty() => self.go_tab((self.tab + 1) % self.docs.len()),
            "prev" if !self.docs.is_empty() => self.go_tab((self.tab + self.docs.len() - 1) % self.docs.len()),
            "undo" => {
                if self.doc().map(|d| !d.undo()).unwrap_or(false) {
                    self.say("Nada más que deshacer");
                }
            }
            "redo" => {
                if self.doc().map(|d| !d.redo()).unwrap_or(false) {
                    self.say("Nada más que rehacer");
                }
            }
            "find" | "replace" if !self.docs.is_empty() => {
                let sel = self.docs[self.tab].sel_text();
                let mut f = self.find.take().unwrap_or_default();
                if !sel.is_empty() && !sel.contains('\n') {
                    f.q = Input::new(&sel);
                }
                f.replacing = id == "replace";
                f.in_to = false;
                f.active = true;
                f.q.c = f.q.s.len();
                f.q.fresh = true;
                self.find = Some(f);
                self.focus = Focus::Editor;
            }
            "comment" => self.with(|d| d.toggle_comment()),
            "move-up" => self.with(|d| d.move_lines(false)),
            "move-down" => self.with(|d| d.move_lines(true)),
            "dup" => self.with(|d| d.dup_lines()),
            "del-line" => self.with(|d| d.delete_lines()),
            "all" => self.with(|d| {
                d.anchor = Some(Pos::default());
                d.cur = d.end();
            }),
            "copy" => {
                if let Some(d) = self.doc() {
                    // Sin selección se copia la línea entera, como en VS Code.
                    let s = if d.sel().is_some() { d.sel_text() } else { format!("{}\n", d.lines[d.cur.l]) };
                    self.host.copy(&s);
                    self.clip = s;
                }
            }
            "cut" => {
                self.run("copy");
                self.with(|d| if d.sel().is_some() { d.insert("") } else { d.delete_lines() });
            }
            "paste" => {
                let s = self.clip.clone();
                self.paste(&s);
            }
            "sidebar" => {
                self.side = !self.side;
                if self.side {
                    self.show_active();
                } else if self.focus == Focus::Tree {
                    self.focus = Focus::Editor;
                }
                if !self.narrow() {
                    self.save_cfg();
                }
            }
            "tree" => {
                if self.focus == Focus::Tree {
                    self.focus = Focus::Editor;
                    if self.narrow() {
                        self.side = false;
                    }
                } else {
                    if !self.side {
                        self.side = true;
                        self.show_active();
                    }
                    self.focus = Focus::Tree;
                }
            }
            "term" => {
                if self.terms.is_empty() {
                    self.new_term();
                } else if self.term_open && self.focus == Focus::Term {
                    self.term_open = false;
                    self.focus = Focus::Editor;
                } else {
                    self.term_open = true;
                    self.focus = Focus::Term;
                }
            }
            "term-new" => self.new_term(),
            "term-close" => self.close_term(self.term_tab),
            "icons" => {
                self.nerd = !self.nerd;
                self.save_cfg();
                self.say(if self.nerd { "Iconos de Nerd Font. Si ves cuadritos, F6 vuelve a las insignias" } else { "Iconos en modo insignia" });
            }
            "fix" | "format" | "autoformat" | "hover" | "def" | "refs" | "impl" | "type" => self.js_do(id),
            "rename-symbol" => self.js_do("rename"),
            "ext-reply" | "ext-bar" | "ext-settings" | "ext-trust" | "ext-log" => self.js_do(match id {
                "ext-reply" => "reply",
                "ext-bar" => "status",
                "ext-settings" => "settings",
                "ext-trust" => "trust",
                _ => "log",
            }),
            "ext-restart" => self.js_start(true),
            "problems" => self.palette("!", Mode::Any),
            "next-problem" => self.next_diag(),
            "follow" => {
                self.follow_cd = !self.follow_cd;
                self.save_cfg();
                self.say(if self.follow_cd { "El explorador sigue la carpeta de la terminal" } else { "El explorador se queda en esta carpeta" });
                self.follow_term();
            }
            "exts" => self.palette("", Mode::Exts),
            "store" => self.palette("", Mode::Store),
            "usage" => {
                self.comp = None;
                self.overlay = Some(Overlay::Usage { title: "Uso de IA".into(), lines: None, connect: false, top: 0 });
                self.host.usage(self.grid.w.saturating_sub(8).min(72));
            }
            "usage-claude" => self.confirm(
                "Conectar Claude Code",
                "Claude Code le pasará tus porcentajes de 5 horas y de la semana a este editor, y los mostrará en su barra de estado. Se agrega una línea a ~/.claude/settings.json.".into(),
                vec![("Conectar", Yes::Connect), ("Cancelar", Yes::No)],
            ),
            "refresh" => {
                self.refresh();
                self.host.exts();
            }
            "quit" => {
                let n = self.docs.iter().filter(|d| d.dirty()).count();
                if n == 0 {
                    self.quit = true;
                } else {
                    let text = if n == 1 { "Hay 1 archivo con cambios sin guardar.".into() } else { format!("Hay {n} archivos con cambios sin guardar.") };
                    self.confirm("Salir", text, vec![("Guardar todo y salir", Yes::SaveQuit), ("Salir sin guardar", Yes::Quit), ("Cancelar", Yes::No)]);
                }
            }
            _ => {
                if let Some(x) = self.exts.iter().find(|x| x.commands.iter().any(|c| c.0 == id)).cloned() {
                    self.script(&x, &ext::func_name(id), self.tab);
                } else if self.js.commands.iter().any(|c| c.0 == id) {
                    self.js_cmd(id);
                }
            }
        }
    }
    fn with(&mut self, f: impl FnOnce(&mut Doc)) {
        if let Some(d) = self.doc() {
            d.group(f);
        }
    }
    fn paste(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        match &mut self.overlay {
            Some(Overlay::Pal(p)) => {
                p.input.paste(s);
                self.filter(true);
                return;
            }
            Some(Overlay::Prompt { input, .. }) => return input.paste(s),
            Some(_) => return,
            None => {}
        }
        if self.focus == Focus::Term {
            if let Some(t) = self.terms.get_mut(self.term_tab) {
                t.paste(s);
            }
            return;
        }
        if let Some(f) = self.find.as_mut().filter(|f| f.active) {
            return if f.in_to { f.to.paste(s) } else { f.q.paste(s) };
        }
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        self.with(|d| d.insert(&s));
        self.comp = None;
    }

    // ---- entrada ----
    pub fn event(&mut self, e: Ev) {
        match e {
            Ev::Key(k) => {
                self.toast = None;
                self.key(k)
            }
            Ev::Paste(s) => self.paste(&s),
            Ev::Resize(w, h) => {
                let was = self.narrow();
                self.grid.resize(w, h);
                if self.narrow() && !was {
                    self.side = false;
                }
                if let Some(d) = self.doc() {
                    d.follow = true;
                }
            }
            Ev::Focus => {
                self.refresh();
            }
            Ev::Mouse(m, x, y) => self.mouse(m, x, y),
        }
        self.js_tidy();
    }
    fn key(&mut self, k: Key) {
        if self.overlay.is_some() {
            return self.overlay_key(k);
        }
        let ctrl = k.m & CTRL > 0;
        let shift = k.m & SHIFT > 0;
        let in_term = self.focus == Focus::Term;
        // Atajos que funcionan también dentro de la terminal.
        match k.k {
            K::F(1) => return self.run("commands"),
            K::Char('p') if ctrl && shift => return self.run("commands"),
            K::Char('j' | '`') if ctrl => return self.run("term"),
            K::Char(c @ '1'..='9') if k.m == ALT => return self.go_tab(c as usize - '1' as usize),
            K::PgUp | K::PgDn if in_term && shift => {
                if let Some(t) = self.terms.get_mut(self.term_tab) {
                    t.scroll(if k.k == K::PgUp { -8 } else { 8 });
                }
                return;
            }
            _ if in_term => {
                if let Some(t) = self.terms.get_mut(self.term_tab) {
                    t.key(k);
                }
                return;
            }
            _ => {}
        }
        let id = match (k.k, ctrl) {
            (K::F(2), _) => "rename",
            (K::F(6), _) => "icons",
            (K::F(8), _) => "next-problem",
            (K::F(12), _) if shift => "refs",
            (K::F(12), _) => "def",
            (K::Char('f'), _) if k.m & ALT > 0 && shift => "format",
            (K::Enter, false) if k.m == ALT && !self.find.as_ref().map(|f| f.active).unwrap_or(false) => "fix",
            (K::Char('.'), true) => "fix",
            (K::Char('i'), false) if k.m == ALT => "hover",
            (K::Char('r'), false) if k.m == ALT => "rename-symbol",
            (K::Char('p'), false) if k.m == ALT => "problems",
            (K::Char('m'), false) if k.m == ALT => "ext-reply",
            (K::Char('p'), true) => "files",
            (K::Char('f'), true) if shift => "grep",
            (K::Char('f'), false) if k.m == ALT => "grep",
            (K::Char('o'), false) if k.m == ALT => "symbols",
            (K::Char('x'), true) if shift => "store",
            (K::Char('x'), false) if k.m == ALT => "store",
            (K::Char('u'), false) if k.m == ALT => "usage",
            (K::Char('g'), true) => "line",
            (K::Char('s'), true) => "save",
            (K::Char('n'), true) => "new",
            (K::Char('w'), true) => "close",
            (K::Char('q'), true) => "quit",
            (K::Char('b'), true) => "sidebar",
            (K::Char('e'), true) => "tree",
            (K::Tab, true) | (K::PgDn, true) if !shift => "next",
            (K::Tab, true) | (K::PgUp, true) => "prev",
            _ => "",
        };
        if !id.is_empty() {
            return self.run(id);
        }
        for x in &self.exts {
            if let Some((_, _, id)) = x.keys.iter().find(|b| b.0 == k) {
                let id = id.clone();
                return self.run(&id);
            }
        }
        if self.focus == Focus::Tree {
            return self.tree_key(k);
        }
        let id = match (k.k, ctrl) {
            (K::Char('f'), true) => "find",
            (K::Char('r'), true) => "replace",
            _ => "",
        };
        if !id.is_empty() {
            return self.run(id);
        }
        if self.find.as_ref().map(|f| f.active).unwrap_or(false) && self.find_key(k) {
            return;
        }
        if self.docs.is_empty() {
            return;
        }
        self.edit_key(k);
    }
    fn edit_key(&mut self, k: Key) {
        let (ctrl, alt, shift) = (k.m & CTRL > 0, k.m & ALT > 0, k.m & SHIFT > 0);
        if let Some(c) = &mut self.comp {
            let n = c.items.len();
            match k.k {
                K::Down => {
                    c.sel = (c.sel + 1) % n;
                    c.touched = true;
                    return;
                }
                K::Up => {
                    c.sel = (c.sel + n - 1) % n;
                    c.touched = true;
                    return;
                }
                K::Tab => return self.take_comp(),
                // Enter solo acepta si ya se eligió algo con las flechas.
                K::Enter if c.touched => return self.take_comp(),
                K::Esc => {
                    self.comp = None;
                    return;
                }
                _ => {}
            }
        }
        let id = match (k.k, ctrl) {
            (K::Char('z'), true) if shift => "redo",
            (K::Char('z'), true) => "undo",
            (K::Char('y'), true) => "redo",
            (K::Char('c'), true) => "copy",
            (K::Char('x'), true) => "cut",
            (K::Char('v'), true) => "paste",
            (K::Char('a'), true) => "all",
            (K::Char('d'), true) => "dup",
            (K::Char('k'), true) => "del-line",
            (K::Char('/' | '7' | '_'), true) => "comment",
            (K::Up, false) if alt => "move-up",
            (K::Down, false) if alt => "move-down",
            _ => "",
        };
        if !id.is_empty() {
            return self.run(id);
        }
        let page = self.layout().editor.h.saturating_sub(2).max(1) as isize;
        let Some(d) = self.docs.get_mut(self.tab) else { return };
        let (mut typed, mut ask) = (false, false);
        match k.k {
            K::Char(' ') if ctrl => (typed, ask) = (true, true),
            K::Char('h') if ctrl => d.backspace(true),
            K::Char(c) if k.m == 0 => {
                d.type_char(c);
                typed = !c.is_whitespace();
            }
            K::Char(_) => return,
            K::Enter => d.newline(),
            K::Tab if shift => d.indent_lines(true),
            K::Tab => {
                // Un prefijo exacto de snippet se expande con Tab.
                let lang = d.lang.id.clone();
                let sel = d.sel().is_some();
                self.load_snips(&lang);
                let hit = self.word_before().filter(|_| !sel).and_then(|(p, w)| self.snips.get(&lang)?.iter().find(|s| s.prefix == w).map(|s| (p, s.clone())));
                match hit {
                    Some((p, s)) => self.insert_snip(p, &s),
                    None => self.docs[self.tab].tab(),
                }
            }
            K::Back => {
                d.backspace(ctrl || alt);
                typed = self.comp.is_some();
            }
            K::Del => d.delete(ctrl),
            K::Left if !shift && !ctrl && d.sel().is_some() => {
                let p = d.sel().unwrap().0;
                d.go(p, false)
            }
            K::Right if !shift && !ctrl && d.sel().is_some() => {
                let p = d.sel().unwrap().1;
                d.go(p, false)
            }
            K::Left => d.go(if ctrl || alt { d.word_left(d.cur) } else { d.left_of(d.cur) }, shift),
            K::Right => d.go(if ctrl || alt { d.word_right(d.cur) } else { d.right_of(d.cur) }, shift),
            K::Up if ctrl => d.top = d.top.saturating_sub(1),
            K::Down if ctrl => d.top = (d.top + 1).min(d.lines.len() - 1),
            K::Up => d.vertical(-1, shift),
            K::Down => d.vertical(1, shift),
            K::PgUp => d.vertical(-page, shift),
            K::PgDn => d.vertical(page, shift),
            K::Home if ctrl => d.go(Pos::default(), shift),
            K::End if ctrl => d.go(d.end(), shift),
            K::Home => d.home(shift),
            K::End => d.go(Pos { l: d.cur.l, c: usize::MAX }, shift),
            K::Esc => {
                d.anchor = None;
                self.find = None;
            }
            K::F(_) => {}
        }
        if typed {
            self.suggest();
            self.js_complete(ask);
        } else {
            self.comp = None;
        }
    }
    fn find_step(&mut self, back: bool, stay: bool) {
        let Some(q) = self.find.as_ref().map(|f| f.q.s.clone()) else { return };
        let Some(d) = self.docs.get_mut(self.tab) else { return };
        let from = match d.sel() {
            Some((a, _)) if back || stay => a,
            Some((_, b)) => b,
            None => d.cur,
        };
        if let Some((a, b)) = d.find(&q, from, back) {
            d.go(a, false);
            d.go(b, true);
        }
    }
    fn find_key(&mut self, k: Key) -> bool {
        let Some(f) = &mut self.find else { return false };
        match k.k {
            K::Esc => {
                self.find = None;
            }
            K::Tab => {
                f.replacing = true;
                f.in_to = !f.in_to;
            }
            K::Enter if f.in_to && k.m & (ALT | CTRL) > 0 => self.replace_all(),
            K::Enter if f.in_to => {
                let (q, to) = (f.q.s.clone(), f.to.s.clone());
                if let Some(d) = self.doc() {
                    // Solo reemplaza si lo seleccionado es de verdad una coincidencia.
                    let s = d.sel_text();
                    if !s.is_empty() && doc::matches(&s, &q) == vec![(0, s.len())] {
                        d.insert(&to);
                    }
                }
                self.find_step(false, false);
            }
            K::Enter => self.find_step(k.m & SHIFT > 0, false),
            K::Down => self.find_step(false, false),
            K::Up => self.find_step(true, false),
            K::Char(_) if k.m & CTRL > 0 && !matches!(k.k, K::Char('u' | 'h' | 'w')) => {
                f.active = false;
                return false;
            }
            _ => {
                let ch = if f.in_to { f.to.key(k); false } else { f.q.key(k) };
                if ch {
                    self.find_step(false, true);
                }
            }
        }
        true
    }
    fn replace_all(&mut self) {
        let Some((q, to)) = self.find.as_ref().map(|f| (f.q.s.clone(), f.to.s.clone())) else { return };
        let n = self.doc().map(|d| d.group(|d| d.replace_all(&q, &to))).unwrap_or(0);
        self.say(format!("{n} cambios. Ctrl+Z los deshace todos"));
    }
    fn tree_key(&mut self, k: Key) {
        let n = self.tree.len();
        let i = self.tree_sel;
        let is_open = self.tree.get(i).map(|n| (n.dir, n.open)).unwrap_or((false, false));
        match k.k {
            K::Up => self.tree_sel = i.saturating_sub(1),
            K::Down => self.tree_sel = (i + 1).min(n.saturating_sub(1)),
            K::PgUp => self.tree_sel = i.saturating_sub(10),
            K::PgDn => self.tree_sel = (i + 10).min(n.saturating_sub(1)),
            K::Home => self.tree_sel = 0,
            K::End => self.tree_sel = n.saturating_sub(1),
            K::Enter => self.activate(i),
            K::Right if is_open == (true, false) => self.toggle_dir(i),
            K::Left if is_open.1 => self.toggle_dir(i),
            K::Left => {
                if let Some(d) = self.tree.get(i).map(|n| n.depth).filter(|d| *d > 0) {
                    self.tree_sel = (0..i).rev().find(|j| self.tree[*j].depth < d).unwrap_or(0);
                }
            }
            K::Char('n' | 'a') if k.m == 0 => self.run("new-file"),
            K::Char('r') if k.m == 0 => self.run("rename"),
            K::Char('d') if k.m == 0 => self.run("delete"),
            K::Del => self.run("delete"),
            K::Esc | K::Tab => {
                self.focus = Focus::Editor;
                if self.narrow() {
                    self.side = false;
                }
            }
            _ => {}
        }
    }
    fn cancel(&mut self) {
        // Si se cancela la lista de temas, vuelve el que estaba.
        if let Some(Overlay::Pal(Pal { mode: Mode::Themes, .. })) = self.overlay {
            let w = self.want_theme.clone();
            let i = self.theme_list().iter().position(|t| t.0 == w).unwrap_or(0);
            if let Some(t) = self.theme_at(i) {
                self.theme = t;
            }
        }
        self.overlay = None;
    }
    fn overlay_key(&mut self, k: Key) {
        if k.k == K::Esc || (k.k == K::Char('c') && k.m == CTRL) {
            return self.cancel();
        }
        match self.overlay.as_mut().unwrap() {
            Overlay::Pal(p) => {
                let n = p.items.len().max(1);
                match k.k {
                    K::Down => p.sel = (p.sel + 1) % n,
                    K::Up => p.sel = (p.sel + n - 1) % n,
                    K::PgDn => p.sel = (p.sel + 10).min(n - 1),
                    K::PgUp => p.sel = p.sel.saturating_sub(10),
                    K::Enter => return self.accept(),
                    K::F(1) => return self.run("commands"),
                    K::Char('p') if k.m == CTRL => p.sel = (p.sel + 1) % n,
                    _ => {
                        if p.input.key(k) {
                            self.filter(true);
                        }
                    }
                }
                self.preview();
            }
            Overlay::Prompt { input, ask, .. } => {
                if k.k == K::Enter {
                    let (a, s) = (ask.clone(), input.s.clone());
                    self.overlay = None;
                    self.answer(a, &s);
                } else {
                    input.key(k);
                }
            }
            Overlay::Usage { top, connect, .. } => match k.k {
                K::Down => *top += 1,
                K::Up => *top = top.saturating_sub(1),
                K::PgDn => *top += 10,
                K::PgUp => *top = top.saturating_sub(10),
                K::Enter if *connect => self.run("usage-claude"),
                K::F(1) => self.run("commands"),
                _ => {}
            },
            Overlay::Confirm { opts, sel, .. } => match k.k {
                K::Left | K::Up => *sel = (*sel + opts.len() - 1) % opts.len(),
                K::Right | K::Down | K::Tab => *sel = (*sel + 1) % opts.len(),
                K::Enter => {
                    let y = opts[*sel].1.clone();
                    self.overlay = None;
                    self.yes(y);
                }
                _ => {}
            },
        }
    }
    fn pos_at(&self, x: usize, y: usize) -> Pos {
        let e = self.text_rect();
        let d = &self.docs[self.tab];
        let l = (d.top + y.saturating_sub(e.y)).min(d.lines.len() - 1);
        d.at_vcol(l, x.saturating_sub(e.x) + d.left)
    }
    fn mouse(&mut self, m: Mouse, x: usize, y: usize) {
        let hit = self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1.clone());
        match m {
            Mouse::Wheel(n) => match hit {
                Some(Hit::Tree(_) | Hit::TreeBg) => self.tree_top = (self.tree_top as i32 + n * 3).clamp(0, self.tree.len().saturating_sub(1) as i32) as usize,
                Some(Hit::Term) => {
                    if let Some(t) = self.terms.get_mut(self.term_tab) {
                        t.scroll(n * 3);
                    }
                }
                Some(Hit::Item(_) | Hit::Overlay) => {
                    if let Some(Overlay::Usage { top, .. }) = &mut self.overlay {
                        *top = (*top as i32 + n * 3).max(0) as usize;
                    }
                    if let Some(Overlay::Pal(p)) = &mut self.overlay {
                        p.sel = (p.sel as i32 + n).clamp(0, p.items.len().saturating_sub(1) as i32) as usize;
                        self.preview();
                    }
                }
                Some(Hit::Editor | Hit::Scroll | Hit::Comp(_)) => {
                    self.comp = None;
                    if let Some(d) = self.doc() {
                        d.top = (d.top as i64 + n as i64 * 3).clamp(0, d.lines.len() as i64 - 1) as usize;
                    }
                }
                _ => {}
            },
            Mouse::Up => self.drag = None,
            Mouse::Drag => match self.drag {
                Some(Hit::Editor) if !self.docs.is_empty() => {
                    let e = self.text_rect();
                    // Arrastrar por fuera del borde sigue desplazando el texto.
                    if y < e.y || (y == e.y && self.docs[self.tab].top > 0) {
                        let d = &mut self.docs[self.tab];
                        d.top = d.top.saturating_sub(1);
                    }
                    let p = self.pos_at(x, y);
                    self.docs[self.tab].go(p, true);
                }
                Some(Hit::SideEdge) => self.side_w = x.clamp(14, (self.grid.w * 2 / 3).max(15)),
                Some(Hit::TermEdge) => self.term_h = self.grid.h.saturating_sub(y + 1).clamp(4, self.grid.h.saturating_sub(8).max(5)),
                Some(Hit::Scroll) => self.scroll_to(y),
                _ => {}
            },
            Mouse::Down => {
                self.toast = None;
                let Some(hit) = hit else { return };
                self.drag = Some(hit.clone());
                if !matches!(hit, Hit::Comp(_)) {
                    self.comp = None;
                }
                match hit {
                    Hit::Tree(i) => {
                        self.focus = Focus::Tree;
                        self.activate(i);
                    }
                    Hit::TreeBg => self.focus = Focus::Tree,
                    Hit::Tab(i) => self.go_tab(i),
                    Hit::CloseTab(i) => self.close_tab(i, false),
                    Hit::Term => self.focus = Focus::Term,
                    Hit::TermTab(i) => {
                        self.term_tab = i;
                        self.focus = Focus::Term;
                        self.term_dirty = true;
                    }
                    Hit::Item(i) => {
                        if let Some(Overlay::Pal(p)) = &mut self.overlay {
                            p.sel = i;
                        }
                        self.accept();
                    }
                    Hit::Opt(i) => {
                        if let Some(Overlay::Confirm { opts, .. }) = &self.overlay {
                            let y = opts[i].1.clone();
                            self.overlay = None;
                            self.yes(y);
                        }
                    }
                    Hit::Outside => self.cancel(),
                    Hit::Comp(i) => {
                        if let Some(c) = &mut self.comp {
                            c.sel = i;
                        }
                        self.take_comp();
                    }
                    Hit::Cmd(id) => self.run(id),
                    Hit::Scroll => self.scroll_to(y),
                    Hit::Editor if !self.docs.is_empty() => {
                        self.focus = Focus::Editor;
                        if let Some(f) = &mut self.find {
                            f.active = false;
                        }
                        let p = self.pos_at(x, y);
                        let same = self.now.saturating_sub(self.click.0) < 400 && (self.click.1, self.click.2) == (x, y);
                        let n = if same { self.click.3 % 3 + 1 } else { 1 };
                        self.click = (self.now, x, y, n);
                        let d = &mut self.docs[self.tab];
                        d.go(p, false);
                        match n {
                            2 => d.select_word(p),
                            3 => {
                                d.anchor = Some(Pos { l: p.l, c: 0 });
                                d.cur = d.clamp(Pos { l: p.l + 1, c: 0 });
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    fn scroll_to(&mut self, y: usize) {
        let e = self.text_rect();
        if let Some(d) = self.docs.get_mut(self.tab) {
            let f = y.saturating_sub(e.y) as f64 / e.h.max(1) as f64;
            d.top = ((d.lines.len() as f64 * f) as usize).saturating_sub(e.h / 2).min(d.lines.len() - 1);
        }
    }
}

/// Búsqueda por letras salteadas. Devuelve puntaje y letras que coinciden.
pub fn fuzzy(q: &str, s: &str) -> Option<(i32, Vec<usize>)> {
    let fold = |c: char| match c {
        'á' | 'Á' => 'a',
        'é' | 'É' => 'e',
        'í' | 'Í' => 'i',
        'ó' | 'Ó' => 'o',
        'ú' | 'Ú' | 'ü' => 'u',
        c => c.to_lowercase().next().unwrap_or(c),
    };
    let q: Vec<char> = q.chars().filter(|c| !c.is_whitespace()).map(fold).collect();
    if q.is_empty() {
        return Some((0, vec![]));
    }
    let raw: Vec<char> = s.chars().collect();
    let low: Vec<char> = raw.iter().map(|c| fold(*c)).collect();
    let base = raw.iter().rposition(|c| *c == '/').map(|i| i + 1).unwrap_or(0);
    let start = |i: usize| i == 0 || !raw[i - 1].is_alphanumeric() || (raw[i].is_uppercase() && raw[i - 1].is_lowercase());
    let score = |hits: &[usize]| {
        let mut n = 0;
        for (j, i) in hits.iter().enumerate() {
            n += 1 + if *i >= base { 3 } else { 0 } + if start(*i) { 6 } else { 0 };
            if j > 0 {
                n += if hits[j - 1] + 1 == *i { 8 } else { -((i - hits[j - 1]).min(4) as i32) };
            }
        }
        n
    };
    let mut best: Option<(i32, Vec<usize>)> = None;
    let mut consider = |h: Vec<usize>| {
        let n = score(&h);
        if best.as_ref().map(|b| n > b.0).unwrap_or(true) {
            best = Some((n, h));
        }
    };
    // Primero como texto seguido, que es lo que la gente suele teclear.
    for i in 0..(low.len() + 1).saturating_sub(q.len()) {
        if low[i..].starts_with(&q) {
            consider((i..i + q.len()).collect());
        }
    }
    for from in [0, base] {
        let mut i = from;
        let mut h = vec![];
        for c in &q {
            // Prefiere el comienzo de una palabra si la letra aparece allí.
            let Some(first) = (i..low.len()).find(|j| low[*j] == *c) else { break };
            h.push(first);
            i = first + 1;
        }
        if h.len() == q.len() {
            consider(h);
        }
    }
    best.map(|(n, h)| (n - raw.len() as i32 / 12, h))
}
impl Theme {
    pub fn to_json(&self) -> Value {
        let mut v = vec![self.light as u32, self.bg, self.panel, self.line, self.fg, self.dim, self.accent, self.on_accent, self.sel, self.find, self.add, self.modi, self.del];
        v.extend(self.tok);
        v.extend(self.ansi);
        json!(v)
    }
    pub fn from_json(v: &Value, name: &str) -> Option<Theme> {
        let n: Vec<u32> = v.as_array()?.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect();
        if n.len() != 13 + crate::lang::TOKS + 16 || name.is_empty() {
            return None;
        }
        let t = 13 + crate::lang::TOKS;
        Some(Theme {
            name: name.into(), light: n[0] == 1, bg: n[1], panel: n[2], line: n[3], fg: n[4], dim: n[5], accent: n[6], on_accent: n[7], sel: n[8], find: n[9],
            add: n[10], modi: n[11], del: n[12], tok: n[13..t].try_into().ok()?, ansi: n[t..].try_into().ok()?,
        })
    }
}
