//! Temas propios y lectura de temas de VS Code.
use crate::lang::{Tok, TOKS};
use serde_json::Value;

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub name: String,
    pub light: bool,
    pub bg: u32,
    pub panel: u32,
    pub line: u32,
    pub fg: u32,
    pub dim: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub sel: u32,
    pub find: u32,
    pub add: u32,
    pub modi: u32,
    pub del: u32,
    pub tok: [u32; TOKS],
    pub ansi: [u32; 16],
}
const ANSI: [u32; 16] = [
    0x2a3440, 0xf0716e, 0x8fd07a, 0xf0c060, 0x6cb2f5, 0xd394ea, 0x5fd0cf, 0xc8d2dc, 0x5d6b7a, 0xff8a86, 0xa8e494, 0xffd47e, 0x8cc6ff, 0xe4b0f8, 0x84e4e2, 0xf2f6fa,
];
const ANSI_L: [u32; 16] = [
    0x2b2f36, 0xc0362f, 0x2f7d32, 0x9a6700, 0x1d62b8, 0x8a3fb0, 0x0f7a80, 0x6b7280, 0x4b5563, 0xd64a42, 0x3f9142, 0xb07a08, 0x2f78d4, 0xa050c8, 0x178f96, 0x1f2328,
];
pub fn builtins() -> Vec<Theme> {
    vec![
        Theme {
            name: "Marea (oscuro)".into(), light: false, bg: 0x0f1a20, panel: 0x0b1419, line: 0x16262e, fg: 0xd3dfe4, dim: 0x5f7783,
            accent: 0x4fd1b5, on_accent: 0x06201a, sel: 0x23505a, find: 0x6b5a1e, add: 0x7fd88f, modi: 0xe8c068, del: 0xf0716e,
            //     texto     clave     tipo      cadena    número    coment.   función   const     oper.     etiqueta  atributo  título    variable
            tok: [0xd3dfe4, 0xff8f7a, 0x7cc7ff, 0xb5e07a, 0xf5b96b, 0x5f7f8c, 0x6fe3cc, 0xf5b96b, 0x8fa9b5, 0xff8f7a, 0xf2d27c, 0x4fd1b5, 0xb9cbe6],
            ansi: ANSI,
        },
        Theme {
            name: "Papel (claro)".into(), light: true, bg: 0xffffff, panel: 0xf1f4f5, line: 0xeaf3f1, fg: 0x1f2a30, dim: 0x7a8a92,
            accent: 0x0b7a66, on_accent: 0xffffff, sel: 0xb9e3da, find: 0xffe28a, add: 0x2f7d32, modi: 0x9a6700, del: 0xc0362f,
            tok: [0x1f2a30, 0xb3261e, 0x1d62b8, 0x3a7a1c, 0x9a5b00, 0x7a8a92, 0x0b7a66, 0x9a5b00, 0x55656d, 0xb3261e, 0x8a5a00, 0x0b7a66, 0x33507a],
            ansi: ANSI_L,
        },
        Theme {
            name: "Brasa (oscuro cálido)".into(), light: false, bg: 0x211a1d, panel: 0x1a1417, line: 0x2e2428, fg: 0xeadfd8, dim: 0x8a7576,
            accent: 0xff9466, on_accent: 0x2b1108, sel: 0x5a3a3c, find: 0x6b5520, add: 0xa8cf7a, modi: 0xf0c060, del: 0xf0716e,
            tok: [0xeadfd8, 0xff7f8a, 0xf0b0d0, 0xc9d67a, 0xf7a86b, 0x8a7576, 0xffb37a, 0xf7a86b, 0xb09a98, 0xff7f8a, 0xf2cf86, 0xff9466, 0xd8c0e0],
            ansi: ANSI,
        },
    ]
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    f(16) | f(8) | f(0)
}
fn hex(s: &str, over: u32) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    let h: String = if h.len() == 3 || h.len() == 4 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
    let c = u32::from_str_radix(h.get(..6)?, 16).ok()?;
    let a = h.get(6..8).and_then(|a| u32::from_str_radix(a, 16).ok()).unwrap_or(255);
    Some(mix(over, c, a as f32 / 255.0))
}
/// Lee JSON con comentarios y comas finales, como los de VS Code.
pub fn jsonc(s: &str) -> Option<Value> {
    let s = s.trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(s) {
        return Some(v);
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '"' => {
                out.push('"');
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' && i + 1 < c.len() {
                        out.push(c[i]);
                        i += 1;
                    }
                    out.push(c[i]);
                    i += 1;
                }
                out.push('"');
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '}' | ']' => {
                let t = out.trim_end().len();
                if out[..t].ends_with(',') {
                    out.truncate(t - 1);
                }
                out.push(c[i]);
                i += 1;
            }
            x => {
                out.push(x);
                i += 1;
            }
        }
    }
    serde_json::from_str(&out).ok()
}
/// Convierte un tema de VS Code. `load` abre los archivos de "include".
pub fn from_vscode(name: &str, src: &str, light: bool, load: &dyn Fn(&str) -> Option<String>) -> Option<Theme> {
    let mut chain = vec![jsonc(src)?];
    while let Some(inc) = chain.last().and_then(|v| v["include"].as_str()).map(String::from) {
        if chain.len() > 5 {
            break;
        }
        match load(&inc).and_then(|s| jsonc(&s)) {
            Some(v) => chain.push(v),
            None => break,
        }
    }
    let light = match chain[0]["type"].as_str() {
        Some("light") => true,
        Some("dark") => false,
        _ => light,
    };
    let mut t = builtins().remove(if light { 1 } else { 0 });
    t.name = name.into();
    t.light = light;
    let raw = |k: &str| chain.iter().find_map(|v| v["colors"][k].as_str());
    let base = raw("editor.background").and_then(|s| hex(s, 0)).unwrap_or(t.bg);
    let get = |ks: &[&str], over: u32| ks.iter().find_map(|k| raw(k).and_then(|s| hex(s, over)));
    t.bg = base;
    t.fg = get(&["editor.foreground", "foreground"], base).unwrap_or(t.fg);
    t.panel = get(&["sideBar.background", "activityBar.background"], base).unwrap_or_else(|| mix(base, 0, 0.12));
    t.line = get(&["editor.lineHighlightBackground"], base).filter(|c| *c != base).unwrap_or_else(|| mix(base, t.fg, 0.06));
    t.dim = get(&["editorLineNumber.foreground"], base).unwrap_or_else(|| mix(base, t.fg, 0.4));
    t.sel = get(&["editor.selectionBackground"], base).unwrap_or_else(|| mix(base, t.fg, 0.22));
    t.find = get(&["editor.findMatchHighlightBackground", "editor.findMatchBackground"], base).unwrap_or_else(|| mix(base, 0xe0b030, 0.4));
    t.accent = get(&["activityBarBadge.background", "button.background", "statusBar.background", "focusBorder"], base).unwrap_or(t.accent);
    let lum = |c: u32| (c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255);
    t.on_accent = if lum(t.accent) > 1300 { 0x101418 } else { 0xffffff };
    for (i, k) in ["Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White"].iter().enumerate() {
        if let Some(c) = get(&[&format!("terminal.ansi{k}")], base) {
            t.ansi[i] = c;
        }
        if let Some(c) = get(&[&format!("terminal.ansiBright{k}")], base) {
            t.ansi[i + 8] = c;
        }
    }
    t.tok = [t.fg; TOKS];
    // Para cada tipo de token, el alcance de TextMate que mejor lo describe.
    let wants: [(Tok, &[&str]); 12] = [
        (Tok::Kw, &["keyword.control", "keyword", "storage.type", "storage"]),
        (Tok::Type, &["entity.name.type.class", "entity.name.type", "entity.name.class", "support.type", "support.class"]),
        (Tok::Str, &["string.quoted", "string"]),
        (Tok::Num, &["constant.numeric", "constant"]),
        (Tok::Com, &["comment.line", "comment"]),
        (Tok::Func, &["entity.name.function", "support.function", "meta.function-call"]),
        (Tok::Const, &["constant.language", "constant"]),
        (Tok::Op, &["keyword.operator", "punctuation"]),
        (Tok::Tag, &["entity.name.tag"]),
        (Tok::Attr, &["entity.other.attribute-name", "support.type.property-name.json", "support.type.property-name"]),
        (Tok::Head, &["markup.heading", "entity.name.section"]),
        (Tok::Var, &["variable.other.property", "variable.other", "variable"]),
    ];
    let mut rules: Vec<(String, u32)> = vec![];
    for v in chain.iter().rev() {
        for r in v["tokenColors"].as_array().into_iter().flatten() {
            let Some(c) = r["settings"]["foreground"].as_str().and_then(|s| hex(s, base)) else { continue };
            let sc: Vec<&str> = match &r["scope"] {
                Value::String(s) => s.split(',').collect(),
                Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
                _ => continue,
            };
            // Los alcances con espacio solo aplican dentro de otro; se ignoran.
            rules.extend(sc.iter().map(|s| s.trim()).filter(|s| !s.contains(' ')).map(|s| (s.to_string(), c)));
        }
    }
    for (tok, scopes) in wants {
        'scope: for sc in scopes {
            let mut s = *sc;
            loop {
                if let Some(r) = rules.iter().rev().find(|r| r.0 == s) {
                    t.tok[tok as usize] = r.1;
                    break 'scope;
                }
                // Un alcance de un solo nivel, como "entity", es demasiado general.
                match s.rfind('.') {
                    Some(p) if s[..p].contains('.') || matches!(&s[..p], "keyword" | "string" | "comment" | "constant" | "storage" | "variable") => s = &s[..p],
                    _ => break,
                }
            }
        }
    }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tema_de_vscode_con_comentarios_e_include() {
        let base = r##"{"tokenColors":[{"scope":"string","settings":{"foreground":"#00ff00"}}]}"##;
        let src = r##"{ // hola
          "type":"dark","include":"./b.json",
          "colors":{"editor.background":"#101010","editor.selectionBackground":"#ffffff80",},
          "tokenColors":[{"scope":["comment, keyword","entity.name.function"],"settings":{"foreground":"#f00"}},],
        }"##;
        let t = from_vscode("X", src, false, &|_| Some(base.into())).unwrap();
        assert_eq!(t.bg, 0x101010);
        assert_eq!(t.sel, 0x888888);
        assert_eq!(t.tok[Tok::Str as usize], 0x00ff00);
        assert_eq!(t.tok[Tok::Func as usize], 0xff0000);
    }
}
