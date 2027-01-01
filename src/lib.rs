//! tx: un editor de código que vive en la terminal.
//! El núcleo no sabe si corre en una terminal de verdad o en el navegador:
//! todo lo que toca el sistema pasa por el trait `Host`.
pub mod app;
pub mod doc;
pub mod ext;
pub mod grid;
pub mod host;
pub mod icons;
pub mod js;
pub mod lang;
pub mod term;
pub mod theme;
pub mod tm;
pub mod ui;
pub mod uso;
#[cfg(target_arch = "wasm32")]
pub mod web;
