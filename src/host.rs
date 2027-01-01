//! Lo que el editor le pide al sistema donde corre.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Git {
    New,
    Mod,
    Del,
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub text: String,
}
/// Una extensión tal como la muestra la tienda.
#[derive(Clone, Debug)]
pub struct StoreItem {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub version: String,
    pub downloads: u64,
}
/// Respuestas que llegan después, desde otros hilos.
pub enum Msg {
    Index(Vec<PathBuf>),
    Found(u64, Vec<Hit>),
    Git(String, Vec<(PathBuf, Git)>),
    Exts(Vec<crate::ext::Ext>),
    Store(u64, Result<Vec<StoreItem>, String>),
    /// Carpeta de la extensión instalada y un resumen de lo que trae.
    Installed(Result<(String, String), String>),
    /// Informe de uso de IA y si falta conectar Claude Code.
    Usage(Vec<crate::uso::Line>, bool),
    Term(usize, Vec<u8>),
    TermExit(usize),
    /// Un mensaje del motor de extensiones, con el número del motor que lo mandó.
    Js(u64, serde_json::Value),
    JsEnd(u64),
}
/// Por donde se le habla al motor de extensiones. Al soltarlo, el motor se cierra.
pub trait Pipe {
    fn send(&self, line: &str);
}
pub trait Shell {
    fn write(&mut self, b: &[u8]);
    fn resize(&mut self, cols: u16, rows: u16);
    /// Carpeta en la que está el shell, si el sistema deja saberlo.
    fn cwd(&self) -> Option<PathBuf> {
        None
    }
}
pub type Res<T> = Result<T, String>;

pub trait Host {
    fn list(&self, p: &Path) -> Res<Vec<(String, bool)>>;
    fn read(&self, p: &Path) -> Res<Vec<u8>>;
    fn write(&self, p: &Path, b: &[u8]) -> Res<()>;
    fn mkdir(&self, p: &Path) -> Res<()>;
    fn rename(&self, a: &Path, b: &Path) -> Res<()>;
    fn remove(&self, p: &Path) -> Res<()>;
    fn is_dir(&self, p: &Path) -> bool;
    fn exists(&self, p: &Path) -> bool;
    /// ¿Son la misma carpeta, aunque una pase por un enlace?
    fn same(&self, a: &Path, b: &Path) -> bool {
        a == b
    }
    fn mtime(&self, p: &Path) -> Option<u64>;
    fn index(&self, root: &Path);
    fn search(&self, root: &Path, q: &str, id: u64);
    fn git(&self, root: &Path);
    fn exts(&self);
    fn store(&self, q: &str, id: u64);
    fn install(&self, id: &str);
    fn usage(&self, width: usize);
    fn connect_claude(&self) -> Res<()>;
    fn uninstall(&self, dir: &Path) -> Res<()>;
    fn shell(&self, id: usize, cwd: &Path, cols: u16, rows: u16) -> Res<Box<dyn Shell>>;
    /// Arranca el motor de extensiones de JavaScript.
    fn js(&self, _root: &Path, _dark: bool, _gen: u64) -> Res<Option<Box<dyn Pipe>>> {
        Ok(None)
    }
    fn copy(&self, s: &str);
    fn save_config(&self, s: &str);
}
