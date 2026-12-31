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
/// Respuestas que llegan después, desde otros hilos.
pub enum Msg {
    Index(Vec<PathBuf>),
    Found(u64, Vec<Hit>),
    Git(String, Vec<(PathBuf, Git)>),
    Exts(Vec<crate::ext::Ext>),
    Term(usize, Vec<u8>),
    TermExit(usize),
}
pub trait Shell {
    fn write(&mut self, b: &[u8]);
    fn resize(&mut self, cols: u16, rows: u16);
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
    fn mtime(&self, p: &Path) -> Option<u64>;
    fn index(&self, root: &Path);
    fn search(&self, root: &Path, q: &str, id: u64);
    fn git(&self, root: &Path);
    fn exts(&self);
    fn shell(&self, id: usize, cwd: &Path, cols: u16, rows: u16) -> Res<Box<dyn Shell>>;
    fn copy(&self, s: &str);
    fn save_config(&self, s: &str);
}
