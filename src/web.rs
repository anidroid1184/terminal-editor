//! Versión para el navegador: el mismo editor sobre un disco en memoria.
use crate::app::App;
use crate::doc::matches;
use crate::ext;
use crate::grid::{Ev, Key, Mouse, K};
use crate::host::{Git, Hit, Host, Msg, Res, Shell};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
struct Disk {
    files: BTreeMap<PathBuf, (Vec<u8>, u64)>,
    dirs: std::collections::BTreeSet<PathBuf>,
    orig: BTreeMap<PathBuf, Vec<u8>>,
    clock: u64,
    out: VecDeque<Msg>,
}
type Fs = Rc<RefCell<Disk>>;
#[derive(Clone)]
struct Web(Fs);

impl Host for Web {
    fn list(&self, p: &Path) -> Res<Vec<(String, bool)>> {
        let d = self.0.borrow();
        let name = |x: &PathBuf| x.file_name().unwrap().to_string_lossy().to_string();
        let mut v: Vec<_> = d.dirs.iter().filter(|x| x.parent() == Some(p)).map(|x| (name(x), true)).collect();
        v.extend(d.files.keys().filter(|x| x.parent() == Some(p)).map(|x| (name(x), false)));
        Ok(v)
    }
    fn read(&self, p: &Path) -> Res<Vec<u8>> {
        self.0.borrow().files.get(p).map(|f| f.0.clone()).ok_or("no existe".into())
    }
    fn write(&self, p: &Path, b: &[u8]) -> Res<()> {
        let mut d = self.0.borrow_mut();
        d.clock += 1;
        let c = d.clock;
        d.files.insert(p.into(), (b.to_vec(), c));
        Ok(())
    }
    fn mkdir(&self, p: &Path) -> Res<()> {
        for a in p.ancestors().filter(|a| a.starts_with("/demo") && *a != Path::new("/demo")) {
            self.0.borrow_mut().dirs.insert(a.into());
        }
        Ok(())
    }
    fn rename(&self, a: &Path, b: &Path) -> Res<()> {
        let mut d = self.0.borrow_mut();
        let to = |p: &PathBuf| match p.strip_prefix(a) {
            Ok(r) if r.as_os_str().is_empty() => b.to_path_buf(),
            Ok(r) => b.join(r),
            Err(_) => p.clone(),
        };
        d.files = std::mem::take(&mut d.files).into_iter().map(|(p, f)| (to(&p), f)).collect();
        d.dirs = std::mem::take(&mut d.dirs).into_iter().map(|p| to(&p)).collect();
        Ok(())
    }
    fn remove(&self, p: &Path) -> Res<()> {
        let mut d = self.0.borrow_mut();
        d.files.retain(|x, _| !x.starts_with(p));
        d.dirs.retain(|x| !x.starts_with(p));
        Ok(())
    }
    fn is_dir(&self, p: &Path) -> bool {
        p == Path::new("/demo") || self.0.borrow().dirs.contains(p)
    }
    fn exists(&self, p: &Path) -> bool {
        self.is_dir(p) || self.0.borrow().files.contains_key(p)
    }
    fn mtime(&self, p: &Path) -> Option<u64> {
        self.0.borrow().files.get(p).map(|f| f.1)
    }
    fn index(&self, _: &Path) {
        let mut d = self.0.borrow_mut();
        let v = d.files.keys().cloned().collect();
        d.out.push_back(Msg::Index(v));
    }
    fn search(&self, _: &Path, q: &str, id: u64) {
        let mut d = self.0.borrow_mut();
        let mut v = vec![];
        for (p, (b, _)) in &d.files {
            for (line, t) in String::from_utf8_lossy(b).lines().enumerate() {
                if !matches(t, q).is_empty() {
                    v.push(Hit { path: p.clone(), line, text: t.into() });
                }
            }
        }
        d.out.push_back(Msg::Found(id, v));
    }
    fn git(&self, _: &Path) {
        let mut d = self.0.borrow_mut();
        let v = d
            .files
            .iter()
            .filter_map(|(p, f)| match d.orig.get(p) {
                None => Some((p.clone(), Git::New)),
                Some(o) if *o != f.0 => Some((p.clone(), Git::Mod)),
                _ => None,
            })
            .collect();
        d.out.push_back(Msg::Git("main".into(), v));
    }
    fn exts(&self) {
        self.0.borrow_mut().out.push_back(Msg::Exts(ext::builtins()));
    }
    fn store(&self, _: &str, id: u64) {
        self.0.borrow_mut().out.push_back(Msg::Store(id, Err("la demo no se conecta a la tienda; en tu computador sí".into())));
    }
    fn install(&self, _: &str) {}
    fn usage(&self, _: usize) {
        let l = |s: &str| vec![(s.to_string(), crate::uso::Tone::Dim)];
        self.0.borrow_mut().out.push_back(Msg::Usage(vec![l("La demo no puede leer tu equipo."), l("En tu computador verás aquí Claude Code, Codex, Gemini CLI y Cursor.")], false));
    }
    fn connect_claude(&self) -> Res<()> {
        Err("la demo no puede cambiar tu equipo".into())
    }
    fn uninstall(&self, _: &Path) -> Res<()> {
        Ok(())
    }
    fn shell(&self, id: usize, cwd: &Path, _: u16, _: u16) -> Res<Box<dyn Shell>> {
        let s = Sim { fs: self.clone(), id, cwd: cwd.into(), line: String::new() };
        s.out("\x1b[2mTerminal de demostración: en tu computador aquí corre tu shell de verdad.\r\nPrueba: ls, cat README.md, tree, ayuda\x1b[0m\r\n");
        s.ask();
        Ok(Box::new(s))
    }
    fn copy(&self, s: &str) {
        unsafe { js_copy(s.as_ptr(), s.len()) }
    }
    fn save_config(&self, _: &str) {}
}
#[link(wasm_import_module = "env")]
extern "C" {
    fn js_copy(p: *const u8, n: usize);
}

/// Un shell mínimo, solo para que la demo tenga con qué jugar.
struct Sim {
    fs: Web,
    id: usize,
    cwd: PathBuf,
    line: String,
}
impl Sim {
    fn out(&self, s: &str) {
        self.fs.0.borrow_mut().out.push_back(Msg::Term(self.id, s.as_bytes().to_vec()));
    }
    fn ask(&self) {
        let d = self.cwd.strip_prefix("/").unwrap_or(&self.cwd).display().to_string();
        self.out(&format!("\x1b[1;32m{d}\x1b[0m \x1b[36m❯\x1b[0m "));
    }
    fn tree(&self, p: &Path, ind: &str, o: &mut String) {
        for (n, d) in self.fs.list(p).unwrap_or_default() {
            o.push_str(&format!("{ind}{}\r\n", if d { format!("\x1b[1;34m{n}/\x1b[0m") } else { n.clone() }));
            if d {
                self.tree(&p.join(n), &format!("{ind}  "), o);
            }
        }
    }
    fn run(&mut self, l: &str) {
        let mut w = l.split_whitespace();
        let c = w.next().unwrap_or("");
        let a = w.next().unwrap_or("").trim_matches('\'').to_string();
        let p = if a == ".." { self.cwd.parent().filter(|p| p.starts_with("/demo")).unwrap_or(&self.cwd).to_path_buf() } else { self.cwd.join(&a) };
        let p = if a.is_empty() { self.cwd.clone() } else { p };
        match c {
            "" => {}
            "ls" => {
                let v = self.fs.list(&p).unwrap_or_default();
                let s: Vec<String> = v.into_iter().map(|(n, d)| if d { format!("\x1b[1;34m{n}/\x1b[0m") } else { n }).collect();
                self.out(&format!("{}\r\n", s.join("  ")));
            }
            "tree" => {
                let mut o = String::new();
                self.tree(&p, "", &mut o);
                self.out(&o);
            }
            "cat" => match self.fs.read(&p) {
                Ok(b) => self.out(&format!("{}\r\n", String::from_utf8_lossy(&b).trim_end().replace('\n', "\r\n"))),
                Err(_) => self.out(&format!("cat: {a}: no existe\r\n")),
            },
            "cd" if self.fs.is_dir(&p) => self.cwd = p,
            "cd" => self.out(&format!("cd: {a}: no existe\r\n")),
            "touch" if !a.is_empty() => {
                if !self.fs.exists(&p) {
                    let _ = self.fs.write(&p, b"");
                }
            }
            "mkdir" if !a.is_empty() => {
                let _ = self.fs.mkdir(&p);
            }
            "pwd" => self.out(&format!("{}\r\n", self.cwd.display())),
            "echo" => self.out(&format!("{}\r\n", l[4..].trim())),
            "clear" => self.out("\x1b[2J\x1b[H"),
            "ayuda" | "help" => self.out("ls  tree  cat  cd  touch  mkdir  pwd  echo  clear\r\n"),
            _ => self.out(&format!("\x1b[33m{c}\x1b[0m no corre en la demo; en tu computador sí.\r\n")),
        }
    }
}
impl Shell for Sim {
    fn write(&mut self, b: &[u8]) {
        let s = String::from_utf8_lossy(b).to_string();
        if s.starts_with('\x1b') {
            return;
        }
        for c in s.chars() {
            match c {
                '\r' => {
                    self.out("\r\n");
                    let l = std::mem::take(&mut self.line);
                    self.run(l.trim());
                    self.ask();
                }
                '\x7f' => {
                    if self.line.pop().is_some() {
                        self.out("\x08 \x08");
                    }
                }
                '\x03' => {
                    self.line.clear();
                    self.out("^C\r\n");
                    self.ask();
                }
                c if !c.is_control() => {
                    self.line.push(c);
                    self.out(&c.to_string());
                }
                _ => {}
            }
        }
    }
    fn resize(&mut self, _: u16, _: u16) {}
}

struct Page {
    app: App,
    fs: Fs,
    out: Vec<u32>,
    buf: Vec<u8>,
}
thread_local! { static P: RefCell<Option<Page>> = const { RefCell::new(None) }; }
static DEMO: &[(&str, &str)] = &[
    ("README.md", include_str!("../docs/demo/README.md")),
    ("src/main.rs", include_str!("../docs/demo/main.rs")),
    ("src/sensores.py", include_str!("../docs/demo/sensores.py")),
    ("web/index.html", include_str!("../docs/demo/index.html")),
    ("web/estilo.css", include_str!("../docs/demo/estilo.css")),
    ("web/app.js", include_str!("../docs/demo/app.js")),
    ("placa/parpadeo.ino", include_str!("../docs/demo/parpadeo.ino")),
    ("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    ("datos.json", "{\n  \"estacion\": \"Taller\",\n  \"activa\": true,\n  \"limites\": { \"min\": 18, \"max\": 27.5 }\n}\n"),
    (".gitignore", "/target\n"),
];

fn with<R>(f: impl FnOnce(&mut Page) -> R) -> R {
    P.with(|p| f(p.borrow_mut().as_mut().expect("tx_init primero")))
}
fn pump(p: &mut Page) {
    for _ in 0..1000 {
        let m = p.fs.borrow_mut().out.pop_front();
        match m {
            Some(m) => p.app.msg(m),
            None => break,
        }
    }
    if p.app.term_dirty {
        p.app.term_dirty = false;
        p.app.refresh();
    }
    if p.app.quit {
        p.app.quit = false;
        p.app.say("En la demo no hay a dónde salir");
    }
}
fn ev(e: Ev) {
    with(|p| {
        p.app.event(e);
        pump(p);
    })
}
#[no_mangle]
pub extern "C" fn tx_init(w: usize, h: usize) {
    let fs: Fs = Default::default();
    let host = Web(fs.clone());
    let root = PathBuf::from("/demo");
    for (n, s) in DEMO {
        let p = root.join(n);
        let _ = host.mkdir(p.parent().unwrap());
        let _ = host.write(&p, s.as_bytes());
        fs.borrow_mut().orig.insert(p, s.as_bytes().to_vec());
    }
    let mut app = App::new(Box::new(host), root.clone(), &serde_json::json!({ "nerdFont": true }), w, h);
    app.open(&root.join("src/main.rs"), None);
    app.after_first_frame();
    let mut p = Page { app, fs, out: vec![], buf: vec![] };
    pump(&mut p);
    P.with(|x| *x.borrow_mut() = Some(p));
}
#[no_mangle]
pub extern "C" fn tx_buf(n: usize) -> *mut u8 {
    with(|p| {
        p.buf.resize(n, 0);
        p.buf.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn tx_paste() {
    let s = with(|p| String::from_utf8_lossy(&p.buf).to_string());
    ev(Ev::Paste(s));
}
/// `k`: un carácter, o 0x110000 + número de tecla especial.
#[no_mangle]
pub extern "C" fn tx_key(k: u32, m: u32) {
    let k = match k.checked_sub(0x110000) {
        None => match char::from_u32(k) {
            Some(c) => K::Char(c),
            None => return,
        },
        Some(n) => match n {
            0 => K::Enter,
            1 => K::Tab,
            2 => K::Esc,
            3 => K::Back,
            4 => K::Del,
            5 => K::Up,
            6 => K::Down,
            7 => K::Left,
            8 => K::Right,
            9 => K::Home,
            10 => K::End,
            11 => K::PgUp,
            12 => K::PgDn,
            n => K::F((n - 20) as u8),
        },
    };
    ev(Ev::Key(Key::new(k, m as u8)));
}
#[no_mangle]
pub extern "C" fn tx_mouse(kind: u32, x: usize, y: usize, now: f64) {
    with(|p| p.app.now = now as u64);
    ev(Ev::Mouse(
        match kind {
            0 => Mouse::Down,
            1 => Mouse::Drag,
            2 => Mouse::Up,
            3 => Mouse::Wheel(-1),
            _ => Mouse::Wheel(1),
        },
        x,
        y,
    ));
}
#[no_mangle]
pub extern "C" fn tx_resize(w: usize, h: usize) {
    ev(Ev::Resize(w, h));
}
#[no_mangle]
pub extern "C" fn tx_run(i: usize) {
    with(|p| {
        p.app.overlay = None;
        p.app.run(["files", "commands", "tree", "term", "save", "undo", "theme", "grep"][i.min(7)]);
        pump(p);
    })
}
/// Dibuja y devuelve la cuadrícula: ancho, alto, cursor x, cursor y, fondo, y 4 números por celda.
#[no_mangle]
pub extern "C" fn tx_frame() -> *const u32 {
    with(|p| {
        p.app.draw();
        let g = &p.app.grid;
        let (cx, cy) = p.app.cursor.map(|c| (c.0 as u32, c.1 as u32)).unwrap_or((u32::MAX, 0));
        p.out.clear();
        p.out.extend([g.w as u32, g.h as u32, cx, cy, p.app.theme.panel, p.app.theme.accent]);
        for c in &g.cells {
            p.out.extend([c.ch as u32, c.fg, c.bg, c.at as u32]);
        }
        p.out.as_ptr()
    })
}
