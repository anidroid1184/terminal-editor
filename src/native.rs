//! Versión de escritorio: terminal real, disco real y shell real.
use crossterm::event::{self as ce, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ignore::{WalkBuilder, WalkState};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tx::uso;
use tx::app::App;
use tx::doc::{matches, Pos};
use tx::ext::{self, Ext, Src};
use tx::grid::{Cell, Ev, Grid, Key, Mouse, ALT, BOLD, CTRL, ITALIC, K, SHIFT, UNDER};
use tx::host::{Git, Hit, Host, Msg, Pipe, Res, Shell};

use crate::tienda;

enum In {
    Ev(Ev),
    Msg(Msg),
}

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}
fn conf_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("TX_CONFIG") {
        return d.into();
    }
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("tx")
}

struct Native {
    tx: Sender<In>,
    shop: Arc<AtomicU64>,
    gen: Arc<AtomicU64>,
}
fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn walk(root: &Path) -> ignore::WalkParallel {
    WalkBuilder::new(root).hidden(false).filter_entry(|e| !matches!(e.file_name().to_str(), Some(".git" | "node_modules" | "target" | "__pycache__" | ".venv"))).build_parallel()
}

impl Host for Native {
    fn list(&self, p: &Path) -> Res<Vec<(String, bool)>> {
        let rd = std::fs::read_dir(p).map_err(e2s)?;
        Ok(rd
            .flatten()
            .map(|e| {
                let dir = match e.file_type() {
                    Ok(t) if t.is_symlink() => e.path().is_dir(),
                    Ok(t) => t.is_dir(),
                    Err(_) => false,
                };
                (e.file_name().to_string_lossy().to_string(), dir)
            })
            .collect())
    }
    fn read(&self, p: &Path) -> Res<Vec<u8>> {
        let m = std::fs::metadata(p).map_err(e2s)?;
        if !m.is_file() {
            return Err("no es un archivo".into());
        }
        if m.len() > 500 << 20 {
            return Err("pesa más de 500 MB".into());
        }
        std::fs::read(p).map_err(e2s)
    }
    fn write(&self, p: &Path, b: &[u8]) -> Res<()> {
        std::fs::write(p, b).map_err(e2s)
    }
    fn mkdir(&self, p: &Path) -> Res<()> {
        std::fs::create_dir_all(p).map_err(e2s)
    }
    fn rename(&self, a: &Path, b: &Path) -> Res<()> {
        std::fs::rename(a, b).map_err(e2s)
    }
    fn remove(&self, p: &Path) -> Res<()> {
        // Un enlace a una carpeta se quita sin tocar lo que hay al otro lado.
        let m = std::fs::symlink_metadata(p).map_err(e2s)?;
        if m.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }.map_err(e2s)
    }
    fn is_dir(&self, p: &Path) -> bool {
        p.is_dir()
    }
    fn exists(&self, p: &Path) -> bool {
        p.symlink_metadata().is_ok()
    }
    fn same(&self, a: &Path, b: &Path) -> bool {
        a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
    }
    fn mtime(&self, p: &Path) -> Option<u64> {
        let m = p.metadata().ok()?.modified().ok()?;
        m.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_nanos() as u64)
    }
    fn index(&self, root: &Path) {
        let (tx, root) = (self.tx.clone(), root.to_path_buf());
        std::thread::spawn(move || {
            let (out, n) = (Mutex::new(vec![]), AtomicU64::new(0));
            walk(&root).run(|| {
                Box::new(|e| {
                    let Ok(e) = e else { return WalkState::Continue };
                    if e.file_type().map(|t| !t.is_dir()).unwrap_or(false) {
                        out.lock().unwrap().push(e.into_path());
                        if n.fetch_add(1, Ordering::Relaxed) > 200_000 {
                            return WalkState::Quit;
                        }
                    }
                    WalkState::Continue
                })
            });
            let _ = tx.send(In::Msg(Msg::Index(out.into_inner().unwrap())));
        });
    }
    fn search(&self, root: &Path, q: &str, id: u64) {
        self.gen.store(id, Ordering::Relaxed);
        let (tx, root, q, gen) = (self.tx.clone(), root.to_path_buf(), q.to_string(), self.gen.clone());
        std::thread::spawn(move || {
            // Mientras se teclea rápido, solo la última búsqueda sigue viva.
            std::thread::sleep(Duration::from_millis(60));
            let out = Mutex::new(vec![]);
            walk(&root).run(|| {
                Box::new(|e| {
                    if gen.load(Ordering::Relaxed) != id {
                        return WalkState::Quit;
                    }
                    let Ok(e) = e else { return WalkState::Continue };
                    if !e.file_type().map(|t| t.is_file()).unwrap_or(false) || e.metadata().map(|m| m.len() > 4 << 20).unwrap_or(true) {
                        return WalkState::Continue;
                    }
                    let Ok(s) = std::fs::read_to_string(e.path()) else { return WalkState::Continue };
                    let mut v = vec![];
                    for (line, t) in s.lines().enumerate() {
                        if t.len() < 5000 && !matches(t, &q).is_empty() {
                            v.push(Hit { path: e.path().into(), line, text: t.into() });
                            if v.len() >= 50 {
                                break;
                            }
                        }
                    }
                    let mut o = out.lock().unwrap();
                    o.extend(v);
                    if o.len() > 500 { WalkState::Quit } else { WalkState::Continue }
                })
            });
            if gen.load(Ordering::Relaxed) == id {
                let mut v = out.into_inner().unwrap();
                v.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
                let _ = tx.send(In::Msg(Msg::Found(id, v)));
            }
        });
    }
    fn git(&self, root: &Path) {
        let (tx, root) = (self.tx.clone(), root.to_path_buf());
        std::thread::spawn(move || {
            let run = |a: &[&str]| {
                let o = Command::new("git").args(["--no-optional-locks", "-C"]).arg(&root).args(a).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
                o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
            };
            let Some(top) = run(&["rev-parse", "--show-toplevel"]) else {
                let _ = tx.send(In::Msg(Msg::Git(String::new(), vec![])));
                return;
            };
            let top = PathBuf::from(top.trim_end());
            // Git resuelve enlaces simbólicos; se vuelve a la ruta que ve el usuario.
            let real = root.canonicalize().unwrap_or(root.clone());
            let mut branch = String::new();
            let mut v = vec![];
            let s = run(&["status", "--porcelain", "-b", "-z", "-unormal"]).unwrap_or_default();
            let mut it = s.split('\0');
            while let Some(x) = it.next() {
                if let Some(b) = x.strip_prefix("## ") {
                    let b = b.strip_prefix("No commits yet on ").unwrap_or(b);
                    branch = b.split("...").next().unwrap_or(b).to_string();
                    continue;
                }
                if x.len() < 4 || !x.is_char_boundary(3) {
                    continue;
                }
                let k = match &x[..2] {
                    "??" => Git::New,
                    c if c.starts_with('A') => Git::New,
                    c if c.contains('D') => Git::Del,
                    c => {
                        if c.contains(['R', 'C']) {
                            it.next();
                        }
                        Git::Mod
                    }
                };
                let p = top.join(x[3..].trim_end_matches('/'));
                v.push((p.strip_prefix(&real).map(|r| root.join(r)).unwrap_or(p), k));
            }
            let _ = tx.send(In::Msg(Msg::Git(branch, v)));
        });
    }
    fn exts(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(In::Msg(Msg::Exts(all_exts())));
        });
    }
    fn store(&self, q: &str, id: u64) {
        self.shop.store(id, Ordering::Relaxed);
        let (tx, q, shop) = (self.tx.clone(), q.to_string(), self.shop.clone());
        std::thread::spawn(move || {
            // Se espera a que termine de teclear, para no saturar la tienda.
            std::thread::sleep(Duration::from_millis(300));
            if shop.load(Ordering::Relaxed) == id {
                let _ = tx.send(In::Msg(Msg::Store(id, tienda::search(&q))));
            }
        });
    }
    fn install(&self, id: &str) {
        let (tx, id) = (self.tx.clone(), id.to_string());
        std::thread::spawn(move || {
            let r = tienda::install(&id, &conf_dir().join("extensiones"));
            if r.is_ok() {
                let _ = tx.send(In::Msg(Msg::Exts(all_exts())));
            }
            let _ = tx.send(In::Msg(Msg::Installed(r)));
        });
    }
    fn usage(&self, width: usize) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (v, c) = usage(width);
            let _ = tx.send(In::Msg(Msg::Usage(v, c)));
        });
    }
    fn connect_claude(&self) -> Res<()> {
        connect_claude()
    }
    fn uninstall(&self, dir: &Path) -> Res<()> {
        // Solo se borra dentro de la carpeta del editor, nunca las de VS Code.
        if dir.parent() != Some(&conf_dir().join("extensiones")) {
            return Err("es de VS Code; se quita desde allá".into());
        }
        std::fs::remove_dir_all(dir).map_err(e2s)?;
        self.exts();
        Ok(())
    }
    fn shell(&self, id: usize, cwd: &Path, cols: u16, rows: u16) -> Res<Box<dyn Shell>> {
        let p = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(e2s)?;
        let sh = if cfg!(windows) { "powershell.exe".into() } else { std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()) };
        let mut c = CommandBuilder::new(sh);
        c.cwd(cwd);
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        c.env("TX", "1");
        let mut child = p.slave.spawn_command(c).map_err(e2s)?;
        drop(p.slave);
        let mut r = p.master.try_clone_reader().map_err(e2s)?;
        let w = p.master.take_writer().map_err(e2s)?;
        let (killer, pid) = (child.clone_killer(), child.process_id());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut b = [0; 16384];
            while let Ok(n) = r.read(&mut b) {
                if n == 0 || tx.send(In::Msg(Msg::Term(id, b[..n].to_vec()))).is_err() {
                    break;
                }
            }
        });
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            let _ = tx.send(In::Msg(Msg::TermExit(id)));
        });
        // Un hilo propio para escribir: pegar mucho texto no congela la interfaz.
        let (wt, wr) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut w = w;
            for b in wr {
                if w.write_all(&b).and_then(|_| w.flush()).is_err() {
                    break;
                }
            }
        });
        Ok(Box::new(Pty { m: p.master, w: wt, k: killer, pid }))
    }
    fn js(&self, root: &Path, dark: bool, gen: u64) -> Res<Option<Box<dyn Pipe>>> {
        let conf = conf_dir();
        // Node lee el motor desde un archivo; se renueva solo si este tx trae otro.
        let file = conf.join("motor").join("motor.js");
        if std::fs::read(&file).ok().as_deref() != Some(MOTOR.as_bytes()) {
            std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, MOTOR)).map_err(e2s)?;
        }
        let node = std::env::var("TX_NODE").unwrap_or_else(|_| "node".into());
        let mut c = Command::new(node).arg(&file).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound { "Las extensiones de JavaScript necesitan Node.js: instálalo con sudo apt install nodejs npm".to_string() } else { format!("No arrancó Node.js: {e}") }
        })?;
        let (mut i, o) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
        let (wt, wr) = channel::<String>();
        std::thread::spawn(move || {
            for l in wr {
                if i.write_all(l.as_bytes()).and_then(|_| i.write_all(b"\n")).and_then(|_| i.flush()).is_err() {
                    break;
                }
            }
        });
        let tx = self.tx.clone();
        let (pid, done) = (c.id(), Arc::new(AtomicBool::new(false)));
        let gone = done.clone();
        std::thread::spawn(move || {
            for l in std::io::BufRead::lines(std::io::BufReader::new(o)).map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&l) {
                    if tx.send(In::Msg(Msg::Js(gen, v))).is_err() {
                        break;
                    }
                }
            }
            let _ = c.wait();
            gone.store(true, Ordering::Relaxed);
            let _ = tx.send(In::Msg(Msg::JsEnd(gen)));
        });
        let s = |p: &Path| p.to_string_lossy().to_string();
        let _ = wt.send(serde_json::json!({ "t": "init", "root": s(root), "dir": s(&conf.join("extensiones")), "conf": s(&conf), "dark": dark }).to_string());
        Ok(Some(Box::new(Motor { tx: Some(wt), pid, done })))
    }
    fn copy(&self, s: &str) {
        // OSC 52: la propia terminal lo pone en el portapapeles, incluso por SSH.
        let mut o = std::io::stdout().lock();
        let _ = write!(o, "\x1b]52;c;{}\x07", b64(s.as_bytes()));
        let _ = o.flush();
    }
    fn save_config(&self, s: &str) {
        let d = conf_dir();
        let _ = std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("config.json"), s));
    }
}
const MOTOR: &str = include_str!("../js/motor.js");
struct Motor {
    tx: Option<Sender<String>>,
    pid: u32,
    done: Arc<AtomicBool>,
}
impl Pipe for Motor {
    fn send(&self, line: &str) {
        if let Some(t) = &self.tx {
            let _ = t.send(line.into());
        }
    }
}
impl Drop for Motor {
    fn drop(&mut self) {
        // Al soltar la entrada, Node se cierra solo; si una extensión lo tiene atascado, se termina.
        self.tx = None;
        let (pid, done) = (self.pid, self.done.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            if !done.load(Ordering::Relaxed) {
                let (a, b) = if cfg!(windows) { ("taskkill", vec!["/F".into(), "/PID".into(), pid.to_string()]) } else { ("kill", vec!["-9".to_string(), pid.to_string()]) };
                let _ = Command::new(a).args(b).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        });
    }
}
/// La carpeta donde está parado un proceso.
fn cwd_of(pid: u32) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let o = Command::new("lsof").args(["-a", "-d", "cwd", "-Fn", "-p", &pid.to_string()]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        return String::from_utf8_lossy(&o.stdout).lines().find_map(|l| l.strip_prefix('n').map(PathBuf::from));
    }
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}
struct Pty {
    m: Box<dyn MasterPty + Send>,
    w: Sender<Vec<u8>>,
    k: Box<dyn portable_pty::ChildKiller + Send + Sync>,
    pid: Option<u32>,
}
impl Shell for Pty {
    fn write(&mut self, b: &[u8]) {
        let _ = self.w.send(b.to_vec());
    }
    fn resize(&mut self, cols: u16, rows: u16) {
        let _ = self.m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
    fn cwd(&self) -> Option<PathBuf> {
        cwd_of(self.pid?)
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.k.kill();
    }
}
fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
fn read_exts(dir: &Path) -> Vec<Ext> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v.iter().filter_map(|d| Ext::parse(&std::fs::read_to_string(d.join("package.json")).ok()?, Src::Dir(d.clone()))).filter(Ext::useful).collect()
}
fn all_exts() -> Vec<Ext> {
    let mut v = read_exts(&conf_dir().join("extensiones"));
    // Las propias ganan: una carpeta con el mismo nombre reemplaza a la incluida.
    let names: Vec<String> = v.iter().map(|x| x.name.clone()).collect();
    v.extend(ext::builtins().into_iter().filter(|x| !names.contains(&x.name)));
    for d in [".vscode/extensions", ".vscode-oss/extensions", ".cursor/extensions", ".vscode-server/extensions"] {
        // De VS Code se toman temas, lenguajes y snippets; los programas solo los de la tienda propia.
        v.extend(read_exts(&home().join(d)).into_iter().map(|mut x| {
            x.js = false;
            x
        }).filter(Ext::useful));
    }
    v
}

/// Escribe en la terminal solo las celdas que cambiaron.
struct Screen {
    prev: Vec<Cell>,
    size: (usize, usize),
    rgb: bool,
    buf: String,
}
impl Screen {
    fn color(&mut self, c: u32, bg: bool) {
        use std::fmt::Write;
        let (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255);
        let n = if bg { 48 } else { 38 };
        if self.rgb {
            let _ = write!(self.buf, "\x1b[{n};2;{r};{g};{b}m");
        } else {
            let q = |v: u32| if v < 48 { 0 } else if v < 115 { 1 } else { (v - 35) / 40 };
            let lv = |i: u32| if i == 0 { 0 } else { 55 + i * 40 };
            let (x, y, z) = (q(r), q(g), q(b));
            let cube = lv(x).abs_diff(r).pow(2) + lv(y).abs_diff(g).pow(2) + lv(z).abs_diff(b).pow(2);
            let gi = (((r + g + b) / 3).saturating_sub(3) / 10).min(23);
            let gv = 8 + gi * 10;
            let gray = gv.abs_diff(r).pow(2) + gv.abs_diff(g).pow(2) + gv.abs_diff(b).pow(2);
            let i = if gray < cube { 232 + gi } else { 16 + 36 * x + 6 * y + z };
            let _ = write!(self.buf, "\x1b[{n};5;{i}m");
        }
    }
    fn flush(&mut self, g: &Grid, cursor: Option<(usize, usize)>) -> std::io::Result<()> {
        use std::fmt::Write as _;
        self.buf.clear();
        self.buf.push_str("\x1b[?2026h\x1b[?25l");
        if self.size != (g.w, g.h) {
            self.size = (g.w, g.h);
            self.prev.clear();
            self.buf.push_str("\x1b[0m\x1b[2J");
        }
        let full = self.prev.len() != g.cells.len();
        let mut at = usize::MAX;
        let mut st: Option<(u32, u32, u8)> = None;
        for i in 0..g.cells.len() {
            let c = g.cells[i];
            if c.ch == '\0' {
                // Lo pinta la mitad izquierda, que también debe repintarse si cambió.
                if at == i {
                    at = i + 1;
                }
                continue;
            }
            let wide = g.cells.get(i + 1).map(|n| n.ch == '\0').unwrap_or(false);
            let same = !full && self.prev[i] == c && (!wide || self.prev[i + 1] == g.cells[i + 1]);
            if same {
                continue;
            }
            if at != i || i % g.w == 0 {
                let _ = write!(self.buf, "\x1b[{};{}H", i / g.w + 1, i % g.w + 1);
            }
            if st.map(|s| s.2) != Some(c.at) {
                self.buf.push_str("\x1b[0");
                for (b, n) in [(BOLD, ";1"), (ITALIC, ";3"), (UNDER, ";4")] {
                    if c.at & b > 0 {
                        self.buf.push_str(n);
                    }
                }
                self.buf.push('m');
                st = None;
            }
            if st.map(|s| s.0) != Some(c.fg) {
                self.color(c.fg, false);
            }
            if st.map(|s| s.1) != Some(c.bg) {
                self.color(c.bg, true);
            }
            st = Some((c.fg, c.bg, c.at));
            self.buf.push(c.ch);
            at = i + 1;
            // Tras un ancho o un icono raro el cursor real puede no estar donde creemos.
            if !c.ch.is_ascii() && (wide || c.ch >= '\u{e000}') {
                at = usize::MAX;
            }
        }
        if let Some((x, y)) = cursor {
            let _ = write!(self.buf, "\x1b[{};{}H\x1b[?25h", y + 1, x + 1);
        }
        self.buf.push_str("\x1b[?2026l");
        self.prev.clone_from(&g.cells);
        let mut o = std::io::stdout().lock();
        o.write_all(self.buf.as_bytes())?;
        o.flush()
    }
}

fn conv(e: Event) -> Option<Ev> {
    Some(match e {
        Event::Key(k) if k.kind != KeyEventKind::Release => {
            let mut m = 0;
            for (a, b) in [(KeyModifiers::SHIFT, SHIFT), (KeyModifiers::ALT, ALT), (KeyModifiers::CONTROL, CTRL)] {
                if k.modifiers.contains(a) {
                    m |= b;
                }
            }
            let c = match k.code {
                KeyCode::Char(c) => K::Char(c),
                KeyCode::Enter => K::Enter,
                KeyCode::Tab => K::Tab,
                KeyCode::BackTab => {
                    m |= SHIFT;
                    K::Tab
                }
                KeyCode::Esc => K::Esc,
                KeyCode::Backspace => K::Back,
                KeyCode::Delete => K::Del,
                KeyCode::Up => K::Up,
                KeyCode::Down => K::Down,
                KeyCode::Left => K::Left,
                KeyCode::Right => K::Right,
                KeyCode::Home => K::Home,
                KeyCode::End => K::End,
                KeyCode::PageUp => K::PgUp,
                KeyCode::PageDown => K::PgDn,
                KeyCode::F(n) => K::F(n),
                _ => return None,
            };
            Ev::Key(Key::new(c, m))
        }
        Event::Mouse(m) => {
            let k = match m.kind {
                MouseEventKind::Down(ce::MouseButton::Left) => Mouse::Down,
                MouseEventKind::Drag(ce::MouseButton::Left) => Mouse::Drag,
                MouseEventKind::Up(_) => Mouse::Up,
                MouseEventKind::ScrollUp => Mouse::Wheel(-1),
                MouseEventKind::ScrollDown => Mouse::Wheel(1),
                _ => return None,
            };
            Ev::Mouse(k, m.column as usize, m.row as usize)
        }
        Event::Paste(s) => Ev::Paste(s),
        Event::Resize(w, h) => Ev::Resize(w as usize, h as usize),
        Event::FocusGained => Ev::Focus,
        _ => return None,
    })
}

// Sin 1003 (movimiento libre): solo clics, arrastre y rueda.
const ENTER: &str = "\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?1004h\x1b[>1u\x1b[5 q";
const LEAVE: &str = "\x1b[<1u\x1b[?1004l\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[0 q\x1b[0m\x1b[?25h\x1b[?1049l";
fn enter() -> std::io::Result<()> {
    crossterm::terminal::enable_raw_mode()?;
    #[cfg(windows)]
    crossterm::execute!(std::io::stdout(), ce::EnableMouseCapture)?;
    let mut o = std::io::stdout();
    o.write_all(ENTER.as_bytes())
}
fn leave() {
    #[cfg(windows)]
    let _ = crossterm::execute!(std::io::stdout(), ce::DisableMouseCapture);
    let mut o = std::io::stdout();
    let _ = o.write_all(LEAVE.as_bytes());
    let _ = o.flush();
    let _ = crossterm::terminal::disable_raw_mode();
}

fn help() -> String {
    format!(
        "tx {}: editor de código para la terminal

Uso:
  tx                     abre la carpeta actual
  tx CARPETA             abre esa carpeta
  tx ARCHIVO[:LÍNEA]     abre un archivo
  tx ext                 lista las extensiones y dónde se instalan
  tx ext buscar TEXTO    busca en la tienda Open VSX
  tx ext instalar ID     instala autor.nombre o un archivo .vsix
  tx ext quitar ID       desinstala
  tx ext nueva NOMBRE    crea una extensión de ejemplo
  tx uso                 uso semanal de Claude Code, Codex, Gemini CLI y Cursor
  tx uso conectar        muestra también tus límites de Claude Code
  tx --medir [ARCHIVO]   mide cuánto tarda en pintar la primera pantalla

Atajos:
{}",
        env!("CARGO_PKG_VERSION"),
        tx::ui::keys_help()
    )
}
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
/// Diferencia con UTC en segundos. Donde no hay `date`, los días se cortan en UTC.
fn zone() -> i64 {
    let o = std::process::Command::new("date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let n = o.get(1..).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    (n / 100 * 3600 + n % 100 * 60) * if o.starts_with('-') { -1 } else { 1 }
}
fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| home().join(".claude"))
}
/// Lee los archivos con esa extensión que cambiaron en los últimos 8 días.
fn recent(dir: &Path, exts: &[&str], f: &mut dyn FnMut(&Path, &str)) {
    let Ok(d) = std::fs::read_dir(dir) else { return };
    for e in d.flatten() {
        let (p, Ok(k)) = (e.path(), e.file_type()) else { continue };
        if k.is_dir() {
            recent(&p, exts, f);
        } else if p.extension().is_some_and(|x| exts.iter().any(|y| x == *y)) {
            let new = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|a| a.as_secs() < 8 * 86_400);
            if let (true, Ok(b)) = (new, std::fs::read(&p)) {
                f(&p, &String::from_utf8_lossy(&b));
            }
        }
    }
}
/// El informe de uso y si falta conectar Claude Code para ver sus límites.
fn usage(width: usize) -> (Vec<uso::Line>, bool) {
    let mut v: Vec<uso::Tool> = uso::TOOLS.iter().map(|n| uso::Tool::new(n)).collect();
    let dir = claude_dir();
    v[0].found = dir.join("projects").is_dir();
    recent(&dir.join("projects"), &["jsonl"], &mut |_, s| v[0].claude(s));
    if let Ok(s) = std::fs::read_to_string(conf_dir().join("uso-claude.json")) {
        v[0].claude_limits(&s);
    }
    let connect = v[0].found && v[0].limits.is_empty();
    if connect {
        v[0].notes.push("Para ver tus límites de la semana, conecta Claude Code".into());
    }
    let dir = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".codex"));
    v[1].found = dir.join("sessions").is_dir();
    for d in ["sessions", "archived_sessions"] {
        recent(&dir.join(d), &["jsonl"], &mut |_, s| v[1].codex(s));
    }
    let dir = home().join(".gemini").join("tmp");
    v[2].found = dir.is_dir();
    recent(&dir, &["json", "jsonl"], &mut |p, s| {
        if p.components().any(|c| c.as_os_str() == "chats") {
            v[2].gemini(s)
        }
    });
    // Cursor no deja leer el uso de una cuenta personal: solo se puede exportar a mano.
    let last = [home().join("Downloads"), home().join("Descargas"), conf_dir()]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|d| d.flatten())
        .filter(|e| e.file_name().to_string_lossy().contains("usage-events") && e.path().extension().is_some_and(|x| x == "csv"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max();
    match last.and_then(|(t, p)| Some((t, std::fs::read(p).ok()?))) {
        Some((t, b)) => {
            v[3].found = true;
            v[3].cursor(&String::from_utf8_lossy(&b));
            v[3].notes.push(format!("Exportado hace {}", uso::span(t.elapsed().map(|d| d.as_secs() as i64).unwrap_or(0))));
        }
        None => v[3].notes.extend(["Cursor no deja leerlo solo. En cursor.com/dashboard abre Usage, pulsa", "Export CSV y deja el archivo en Descargas: aparecerá aquí."].map(String::from)),
    }
    (uso::report(&v, now(), zone(), width), connect)
}
fn connect_claude() -> Res<()> {
    let p = claude_dir().join("settings.json");
    let old = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e2s(e)),
    };
    if !claude_dir().is_dir() {
        return Err("no encontré Claude Code en este equipo".into());
    }
    let exe = std::env::current_exe().map_err(e2s)?;
    std::fs::write(&p, uso::connect(&old, &exe.to_string_lossy())?).map_err(e2s)
}
fn usage_cmd(a: &[String]) -> i32 {
    match a.first().map(String::as_str) {
        None => {
            for l in usage(72).0 {
                println!("{}", l.iter().map(|x| x.0.as_str()).collect::<String>().trim_end());
            }
            0
        }
        // Claude Code llama a este comando para dibujar su barra de estado.
        Some("claude") => {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut s);
            let (save, show) = uso::status(&s, now());
            if let Some(b) = save {
                let _ = std::fs::create_dir_all(conf_dir());
                let _ = std::fs::write(conf_dir().join("uso-claude.json"), b);
            }
            println!("{show}");
            0
        }
        Some("conectar") => match connect_claude() {
            Ok(()) => {
                println!("Conectado. Los porcentajes aparecen cuando Claude Code responda de nuevo.");
                0
            }
            Err(e) => {
                eprintln!("No se conectó: {e}");
                1
            }
        },
        _ => {
            eprintln!("Uso: tx uso [conectar]");
            1
        }
    }
}
fn ext_cmd(a: &[String]) -> i32 {
    let dir = conf_dir().join("extensiones");
    match (a.first().map(String::as_str), a.get(1)) {
        (None, _) => {
            println!("Carpeta de extensiones: {}\n", dir.display());
            for x in all_exts() {
                let from = match &x.src {
                    Src::Dir(d) => d.display().to_string(),
                    Src::Mem(_) => "incluida".into(),
                };
                println!("  {:<28} {}  ({from})", x.title, x.summary());
            }
            0
        }
        (Some("buscar"), _) => match tienda::search(&a[1..].join(" ")) {
            Ok(v) => {
                for x in &v {
                    println!("  {:<44} {}", x.id, tx::grid::clip(&format!("{}. {}", x.title, x.desc), 90));
                }
                println!("\nPara instalar: tx ext instalar ID");
                0
            }
            Err(e) => {
                eprintln!("No se pudo buscar: {e}");
                1
            }
        },
        (Some("instalar"), Some(id)) => match tienda::install(id, &dir) {
            Ok((_, s)) => {
                println!("Instalada {s}");
                0
            }
            Err(e) => {
                eprintln!("No se instaló {id}: {e}");
                1
            }
        },
        (Some("quitar"), Some(id)) if !id.contains(['/', '\\']) && !id.starts_with('.') => match std::fs::remove_dir_all(dir.join(id.to_lowercase())) {
            Ok(()) => {
                println!("Quitada {id}");
                0
            }
            Err(e) => {
                eprintln!("No se quitó {id}: {e}");
                1
            }
        },
        (Some("nueva"), Some(n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
            let d = dir.join(n);
            if d.exists() {
                eprintln!("Ya existe {}", d.display());
                return 1;
            }
            let pkg = format!("{{\n  \"name\": \"{n}\",\n  \"displayName\": \"{n}\",\n  \"version\": \"0.1.0\",\n  \"main\": \"main.rhai\",\n  \"contributes\": {{\n    \"commands\": [{{ \"command\": \"{n}.saludar\", \"title\": \"{n}: saludar\" }}],\n    \"keybindings\": [{{ \"key\": \"f9\", \"command\": \"{n}.saludar\" }}]\n  }}\n}}\n");
            let main = "// Cada comando llama a la función con su mismo nombre.\n// Puedes usar: text, set_text, selection, replace_selection, file, language,\n// folder, line, message, terminal, open, command y quote.\nfn saludar() {\n    message(`Hola desde la línea ${line()} de ${file()}`);\n}\n";
            let r = std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("package.json"), pkg)).and_then(|_| std::fs::write(d.join("main.rhai"), main));
            match r {
                Ok(()) => {
                    println!("Creada en {}\nÁbrela con: tx {}", d.display(), d.display());
                    0
                }
                Err(e) => {
                    eprintln!("No se pudo crear: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("Uso: tx ext [buscar TEXTO | instalar ID | quitar ID | nueva NOMBRE]");
            1
        }
    }
}

pub fn main() {
    let t0 = Instant::now();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => return print!("{}", help()),
        Some("-V" | "--version") => return println!("tx {}", env!("CARGO_PKG_VERSION")),
        Some("uso") => std::process::exit(usage_cmd(&args[1..])),
        Some("ext") => std::process::exit(ext_cmd(&args[1..])),
        _ => {}
    }
    let measure = args.first().map(|a| a == "--medir").unwrap_or(false);
    if measure {
        args.remove(0);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let (mut root, mut file, mut at) = (cwd.clone(), None, None);
    if let Some(a) = args.first() {
        let mut p = cwd.join(a);
        if !p.exists() {
            if let Some((f, n)) = a.rsplit_once(':') {
                if let (Ok(n), true) = (n.parse::<usize>(), cwd.join(f).exists()) {
                    p = cwd.join(f);
                    at = Some(Pos { l: n.saturating_sub(1), c: 0 });
                }
            }
        }
        // Quita los "." y ".." para que las rutas se puedan comparar.
        let p: PathBuf = p.components().fold(PathBuf::new(), |mut a, c| {
            match c {
                std::path::Component::ParentDir => {
                    a.pop();
                }
                std::path::Component::CurDir => {}
                c => a.push(c),
            }
            a
        });
        if p.is_dir() {
            root = p;
        } else {
            if !p.starts_with(&cwd) {
                root = p.parent().map(Path::to_path_buf).unwrap_or(cwd);
            }
            file = Some(p);
        }
    }
    let cfg = std::fs::read_to_string(conf_dir().join("config.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null);
    let (tx, rx) = channel();
    let (w, h) = crossterm::terminal::size().unwrap_or((100, 30));
    let host = Native { tx: tx.clone(), shop: Arc::new(AtomicU64::new(0)), gen: Arc::new(AtomicU64::new(0)) };
    let mut app = App::new(Box::new(host), root, &cfg, w.max(1) as usize, h.max(1) as usize);
    if let Some(p) = file {
        if p.exists() {
            app.open(&p, at);
        } else {
            app.docs.push(tx::doc::Doc::new(Some(p), ""));
            app.say("Archivo nuevo: se crea al guardar");
        }
    }
    let rgb = std::env::var("COLORTERM").map(|c| c.contains("truecolor") || c.contains("24bit")).unwrap_or(false) || cfg!(windows) || std::env::var_os("TERMUX_VERSION").is_some();
    let mut scr = Screen { prev: vec![], size: (0, 0), rgb, buf: String::with_capacity(1 << 16) };
    if measure {
        app.draw();
        let _ = scr.flush(&app.grid, app.cursor);
        print!("\x1b[0m\x1b[2J\x1b[H");
        println!("Primera pantalla lista en {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0);
        return;
    }
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        // Un fallo en un hilo auxiliar no debe desarmar la pantalla.
        if std::thread::current().name() == Some("main") {
            leave();
            old(i);
        }
    }));
    if let Err(e) = enter() {
        eprintln!("tx necesita una terminal interactiva: {e}");
        std::process::exit(1);
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut app, &mut scr, tx, rx, t0)));
    match r {
        Ok(Ok(())) => leave(),
        Ok(Err(e)) => {
            leave();
            rescue(&app);
            eprintln!("Se perdió la terminal: {e}");
        }
        Err(_) => {
            rescue(&app);
            std::process::exit(101);
        }
    }
}
/// Si algo falla, lo que no estaba guardado queda en una carpeta aparte.
fn rescue(app: &App) {
    let d = conf_dir().join("recuperado");
    for (i, x) in app.docs.iter().filter(|x| x.dirty()).enumerate() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
        let p = d.join(format!("{n}-{i}-{}", x.name().replace(' ', "-")));
        if std::fs::create_dir_all(&d).and_then(|_| std::fs::write(&p, x.bytes())).is_ok() {
            eprintln!("Cambios sin guardar de {} rescatados en {}", x.name(), p.display());
        }
    }
}

fn run(app: &mut App, scr: &mut Screen, tx: Sender<In>, rx: Receiver<In>, t0: Instant) -> std::io::Result<()> {
    app.draw();
    scr.flush(&app.grid, app.cursor)?;
    app.boot = Some(t0.elapsed().as_secs_f64() * 1000.0);
    let evs = tx;
    std::thread::spawn(move || {
        while let Ok(e) = ce::read() {
            if let Some(e) = conv(e) {
                if evs.send(In::Ev(e)).is_err() {
                    return;
                }
            }
        }
        // Sin entrada no hay forma de seguir: se cierra guardando un rescate.
        let _ = evs.send(In::Ev(Ev::Resize(0, 0)));
    });
    app.after_first_frame();
    app.draw();
    scr.flush(&app.grid, app.cursor)?;
    let mut followed = false;
    loop {
        // Tras actividad en la terminal integrada se mira si se cambió de carpeta,
        // que es inmediato, y un momento después si cambiaron archivos.
        let first = if app.term_dirty {
            match rx.recv_timeout(Duration::from_millis(if followed { 320 } else { 80 })) {
                Ok(x) => Some(x),
                Err(RecvTimeoutError::Timeout) => {
                    if followed {
                        app.term_dirty = false;
                        app.refresh();
                    } else {
                        app.follow_term();
                    }
                    followed = !followed;
                    None
                }
                Err(_) => return Ok(()),
            }
        } else {
            match rx.recv() {
                Ok(x) => Some(x),
                Err(_) => return Ok(()),
            }
        };
        if first.is_some() {
            followed = false;
        }
        app.now = t0.elapsed().as_millis() as u64;
        let mut next = first;
        // Se atiende todo lo pendiente antes de pintar, sin pasar de unos ms.
        let start = Instant::now();
        while let Some(x) = next {
            match x {
                In::Ev(Ev::Resize(0, 0)) => return Err(std::io::Error::other("la entrada se cerró")),
                In::Ev(e) => app.event(e),
                In::Msg(m) => app.msg(m),
            }
            if app.quit {
                return Ok(());
            }
            next = if start.elapsed() < Duration::from_millis(8) { rx.try_recv().ok() } else { None };
        }
        app.js_sync();
        app.draw();
        scr.flush(&app.grid, app.cursor)?;
    }
}
