//! Extensiones. Usan el mismo `package.json` de VS Code, así que los temas y
//! snippets que ya tienes instalados allá sirven aquí. Los comandos propios
//! se escriben en Rhai (`main.rhai`), que corre aislado del sistema.
use crate::grid::Key;
use crate::lang::Tok;
use crate::theme::{self, Theme};
use rhai::{Dynamic, Engine, EvalAltResult, Scope};
use serde_json::Value;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Src {
    Dir(PathBuf),
    Mem(&'static [(&'static str, &'static str)]),
}
#[derive(Clone, Debug)]
pub struct Ext {
    pub name: String,
    pub title: String,
    pub desc: String,
    pub src: Src,
    pub main: Option<String>,
    pub commands: Vec<(String, String)>,
    pub keys: Vec<(Key, String, String)>,
    pub themes: Vec<(String, String, bool)>,
    pub snippets: Vec<(String, String)>,
    pub on_save: bool,
    /// Trae un programa en JavaScript: lo corre el motor de Node.
    pub js: bool,
    pub version: String,
    pub langs: Value,
    vs_langs: Value,
    grammars: Value,
}
pub static BUILTIN: &[&[(&str, &str)]] = &[
    &[("package.json", include_str!("../extensiones/texto/package.json")), ("main.rhai", include_str!("../extensiones/texto/main.rhai"))],
    &[("package.json", include_str!("../extensiones/ejecutar/package.json")), ("main.rhai", include_str!("../extensiones/ejecutar/main.rhai"))],
    &[("package.json", include_str!("../extensiones/snippets/package.json")), ("snippets.json", include_str!("../extensiones/snippets/snippets.json"))],
];

impl Ext {
    pub fn parse(json: &str, src: Src) -> Option<Ext> {
        let v = theme::jsonc(json)?;
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let name = s(&v["name"]);
        if name.is_empty() {
            return None;
        }
        // Los textos tipo "%algo%" son traducciones de VS Code que no cargamos.
        let nls = |t: String, d: &str| if t.is_empty() || t.starts_with('%') { d.to_string() } else { t };
        let c = &v["contributes"];
        let arr = |k: &str| c[k].as_array().cloned().unwrap_or_default();
        let ours = s(&v["main"]).ends_with(".rhai");
        Some(Ext {
            title: nls(s(&v["displayName"]), &name),
            desc: nls(s(&v["description"]), ""),
            main: ours.then(|| s(&v["main"])),
            commands: if ours { arr("commands").iter().map(|x| (s(&x["command"]), s(&x["title"]))).collect() } else { vec![] },
            keys: if ours { arr("keybindings").iter().filter_map(|x| Some((Key::parse(x["key"].as_str()?)?, s(&x["key"]), s(&x["command"])))).collect() } else { vec![] },
            themes: arr("themes").iter().map(|x| (nls(s(&x["label"]), &name), s(&x["path"]), s(&x["uiTheme"]).starts_with("vs") && !s(&x["uiTheme"]).contains("dark"))).collect(),
            snippets: arr("snippets").iter().map(|x| (s(&x["language"]), s(&x["path"]))).collect(),
            js: !ours && v["main"].is_string(),
            version: s(&v["version"]),
            on_save: ours && v["activationEvents"].as_array().map(|a| a.iter().any(|e| e == "onSave")).unwrap_or(false),
            langs: c["txLanguages"].clone(),
            vs_langs: c["languages"].clone(),
            grammars: c["grammars"].clone(),
            name,
            src,
        })
    }
    pub fn useful(&self) -> bool {
        self.main.is_some() || self.js || !self.themes.is_empty() || !self.snippets.is_empty() || self.langs.is_array() || !self.languages().is_empty()
    }
    /// Lenguajes que esta extensión sabe colorear.
    pub fn languages(&self) -> Vec<String> {
        let mut v: Vec<String> = self.grammars.as_array().into_iter().flatten().filter_map(|g| g["language"].as_str().map(String::from)).collect();
        v.dedup();
        v
    }
    /// "3 temas, 1 lenguaje"
    pub fn summary(&self) -> String {
        let mut out = vec![];
        for (n, one, many) in [
            (self.commands.len(), "comando", "comandos"),
            (self.themes.len(), "tema", "temas"),
            (self.languages().len(), "lenguaje", "lenguajes"),
            (self.snippets.len(), "grupo de snippets", "grupos de snippets"),
        ] {
            if n > 0 {
                out.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        }
        if self.js {
            out.push("programa en JavaScript".into());
        }
        out.join(", ")
    }
    /// Las gramáticas se registran aquí, pero solo se leen al abrir un archivo que las use.
    fn register_grammars(&self) {
        let strs = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
        for g in self.grammars.as_array().into_iter().flatten() {
            let (Some(scope), Some(path)) = (g["scopeName"].as_str(), g["path"].as_str()) else { continue };
            // Las gramáticas en XML son de antes de VS Code y casi ya no se usan.
            let (me, p) = (self.clone(), path.to_string());
            crate::tm::add(scope, Box::new(move || me.load(&p)));
            let Some(id) = g["language"].as_str() else { continue };
            for l in self.vs_langs.as_array().into_iter().flatten().filter(|l| l["id"] == id) {
                let mut files: Vec<String> = strs(&l["extensions"]).iter().map(|e| e.trim_start_matches('.').rsplit('.').next().unwrap_or("").to_lowercase()).collect();
                files.extend(strs(&l["filenames"]).iter().map(|f| format!("={f}")));
                let conf = l["configuration"].as_str().and_then(|c| self.load(c)).and_then(|s| theme::jsonc(&s)).unwrap_or(Value::Null);
                let com = &conf["comments"];
                let line = com["lineComment"].as_str().or(com["lineComment"]["comment"].as_str()).map(String::from);
                let b = strs(&com["blockComment"]);
                let name = l["aliases"][0].as_str().unwrap_or(id);
                crate::lang::add_grammar(id, name, files, line.into_iter().collect(), (b.len() == 2).then(|| (b[0].clone(), b[1].clone())), scope);
            }
        }
    }
    pub fn load(&self, rel: &str) -> Option<String> {
        let rel = rel.trim_start_matches("./");
        match &self.src {
            Src::Dir(d) => std::fs::read_to_string(d.join(rel)).ok(),
            Src::Mem(m) => m.iter().find(|f| f.0 == rel).map(|f| f.1.to_string()),
        }
    }
    pub fn theme(&self, i: usize) -> Option<Theme> {
        let (label, path, light) = self.themes.get(i)?;
        let dir = path.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
        theme::from_vscode(label, &self.load(path)?, *light, &|inc| self.load(&format!("{dir}/{}", inc.trim_start_matches("./"))))
    }
    pub fn register_langs(&self) {
        self.register_grammars();
        for l in self.langs.as_array().into_iter().flatten() {
            let list = |k: &str| l[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
            let mut words = vec![];
            for (k, t) in [("keywords", Tok::Kw), ("types", Tok::Type), ("constants", Tok::Const)] {
                words.extend(list(k).into_iter().map(|w| (w, t)));
            }
            let b = list("blockComment");
            let id = l["id"].as_str().unwrap_or("extra");
            crate::lang::add(
                id,
                l["name"].as_str().unwrap_or(id),
                list("extensions").iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect(),
                list("lineComment"),
                (b.len() == 2 && b.iter().all(|s| !s.is_empty())).then(|| (b[0].clone(), b[1].clone())),
                l["quotes"].as_str().unwrap_or("\"'"),
                words,
            );
        }
    }
}
pub fn builtins() -> Vec<Ext> {
    BUILTIN.iter().filter_map(|m| Ext::parse(m[0].1, Src::Mem(m))).collect()
}

/// Lo que ve el script y lo que pide hacer.
#[derive(Default, Clone)]
pub struct Ctx {
    pub text: String,
    pub sel: String,
    pub file: String,
    pub lang: String,
    pub root: String,
    pub line: i64,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    SetText(String),
    Replace(String),
    Msg(String),
    Term(String),
    Open(String),
    Cmd(String),
}
pub struct Scripts {
    engine: Engine,
    st: Rc<RefCell<(Ctx, Vec<Act>)>>,
}
impl Default for Scripts {
    fn default() -> Self {
        Self::new()
    }
}
impl Scripts {
    pub fn new() -> Scripts {
        let mut e = Engine::new();
        // Un script con un bucle infinito no debe congelar el editor.
        e.set_max_operations(20_000_000);
        e.set_max_string_size(64 << 20);
        e.set_max_array_size(4_000_000);
        let st: Rc<RefCell<(Ctx, Vec<Act>)>> = Default::default();
        let s = st.clone();
        e.register_fn("text", move || s.borrow().0.text.clone());
        let s = st.clone();
        e.register_fn("selection", move || s.borrow().0.sel.clone());
        let s = st.clone();
        e.register_fn("file", move || s.borrow().0.file.clone());
        let s = st.clone();
        e.register_fn("language", move || s.borrow().0.lang.clone());
        let s = st.clone();
        e.register_fn("folder", move || s.borrow().0.root.clone());
        let s = st.clone();
        e.register_fn("line", move || s.borrow().0.line);
        let s = st.clone();
        e.register_fn("set_text", move |t: &str| {
            let mut b = s.borrow_mut();
            b.0.text = t.into();
            b.1.push(Act::SetText(t.into()));
        });
        let s = st.clone();
        e.register_fn("replace_selection", move |t: &str| {
            let mut b = s.borrow_mut();
            b.0.sel = String::new();
            b.1.push(Act::Replace(t.into()));
        });
        let make: [(&str, fn(String) -> Act); 4] = [("message", Act::Msg), ("terminal", Act::Term), ("open", Act::Open), ("command", Act::Cmd)];
        for (n, f) in make {
            let s = st.clone();
            e.register_fn(n, move |t: Dynamic| s.borrow_mut().1.push(f(t.to_string())));
        }
        let s = st.clone();
        e.on_print(move |t| s.borrow_mut().1.push(Act::Msg(t.into())));
        // Comillas seguras para armar comandos de shell con nombres raros.
        e.register_fn("quote", |t: &str| if cfg!(windows) { format!("\"{t}\"") } else { format!("'{}'", t.replace('\'', "'\\''")) });
        Scripts { engine: e, st }
    }
    pub fn run(&self, x: &Ext, func: &str, ctx: Ctx) -> Result<Vec<Act>, String> {
        let src = x.main.as_ref().and_then(|m| x.load(m)).ok_or("no encuentro su main.rhai")?;
        let ast = self.engine.compile(src).map_err(|e| e.to_string())?;
        *self.st.borrow_mut() = (ctx, vec![]);
        let r: Result<Dynamic, Box<EvalAltResult>> = self.engine.call_fn(&mut Scope::new(), &ast, func, ());
        let _ = r.map_err(|e| e.to_string())?;
        Ok(std::mem::take(&mut self.st.borrow_mut().1))
    }
}
/// "texto.ordenar-lineas" se resuelve con la función `ordenar_lineas`.
pub fn func_name(cmd: &str) -> String {
    cmd.rsplit('.').next().unwrap_or(cmd).replace('-', "_")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snip {
    pub prefix: String,
    pub body: String,
    pub desc: String,
}
pub fn snippets(src: &str, lang: &str) -> Vec<Snip> {
    let Some(v) = theme::jsonc(src) else { return vec![] };
    let mut out = vec![];
    for (name, s) in v.as_object().into_iter().flatten() {
        if let Some(sc) = s["scope"].as_str() {
            if !sc.split(',').any(|x| x.trim() == lang) {
                continue;
            }
        }
        let body = match &s["body"] {
            Value::String(b) => b.clone(),
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n"),
            _ => continue,
        };
        let pre: Vec<&str> = match &s["prefix"] {
            Value::String(p) => vec![p],
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
            _ => continue,
        };
        for p in pre {
            out.push(Snip { prefix: p.into(), body: body.clone(), desc: s["description"].as_str().unwrap_or(name).into() });
        }
    }
    out
}
/// Resuelve los huecos de un snippet. Devuelve el texto y el tramo a seleccionar.
pub fn expand(body: &str) -> (String, usize, usize) {
    let mut out = String::new();
    let mut stops: Vec<(usize, usize, usize)> = vec![];
    fn go(c: &[char], i: &mut usize, out: &mut String, stops: &mut Vec<(usize, usize, usize)>, nested: bool) {
        while *i < c.len() {
            match c[*i] {
                '\\' if *i + 1 < c.len() => {
                    out.push(c[*i + 1]);
                    *i += 2;
                }
                '}' if nested => return,
                '$' => {
                    let brace = c.get(*i + 1) == Some(&'{');
                    let mut j = *i + if brace { 2 } else { 1 };
                    let s = j;
                    while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                        j += 1;
                    }
                    if j == s {
                        out.push('$');
                        *i += 1;
                        continue;
                    }
                    let num = c[s..j].iter().collect::<String>().parse::<usize>().ok();
                    let a = out.len();
                    *i = j;
                    if brace {
                        match c.get(j) {
                            Some(':') => {
                                *i = j + 1;
                                go(c, i, out, stops, true);
                            }
                            Some('|') => {
                                *i = j + 1;
                                while *i < c.len() && c[*i] != ',' && c[*i] != '|' {
                                    out.push(c[*i]);
                                    *i += 1;
                                }
                                while *i < c.len() && c[*i] != '}' {
                                    *i += 1;
                                }
                            }
                            _ => {
                                while *i < c.len() && c[*i] != '}' {
                                    *i += 1;
                                }
                            }
                        }
                        *i += 1;
                    }
                    if let Some(n) = num {
                        stops.push((if n == 0 { usize::MAX } else { n }, a, out.len()));
                    }
                }
                x => {
                    out.push(x);
                    *i += 1;
                }
            }
        }
    }
    let c: Vec<char> = body.chars().collect();
    go(&c, &mut 0, &mut out, &mut stops, false);
    // Entre huecos con el mismo número, el que trae texto manda.
    let s = stops.iter().min_by_key(|s| (s.0, s.1 == s.2, s.1)).copied().unwrap_or((0, out.len(), out.len()));
    (out, s.1, s.2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snippet_con_huecos() {
        assert_eq!(expand("for ${1:i} in $2 {\n\t$0\n}"), ("for i in  {\n\t\n}".into(), 4, 5));
        assert_eq!(expand("a\\$b ${1|x,y|} ${TM_X:z}"), ("a$b x z".into(), 4, 5));
        assert_eq!(expand("${1:a ${2:b}} }"), ("a b }".into(), 0, 3));
    }
    #[test]
    fn extensiones_incluidas_funcionan() {
        let ex = builtins();
        assert_eq!(ex.len(), BUILTIN.len());
        let s = Scripts::new();
        for x in &ex {
            for (c, _) in &x.commands {
                let ctx = Ctx { text: "b\na\na".into(), sel: "b\na\na".into(), file: "x.py".into(), lang: "python".into(), ..Default::default() };
                let r = s.run(x, &func_name(c), ctx);
                assert!(matches!(&r, Ok(a) if !a.is_empty()), "{c}: {r:?}");
            }
            for (l, f) in &x.snippets {
                assert!(!snippets(&x.load(f).unwrap(), l).is_empty());
            }
        }
        let ctx = Ctx { sel: "b\na\na".into(), ..Default::default() };
        assert_eq!(s.run(&ex[0], "ordenar", ctx).unwrap()[0], Act::Replace("a\na\nb".into()));
    }
    #[test]
    fn un_bucle_infinito_se_corta() {
        static M: &[(&str, &str)] = &[("package.json", r#"{"name":"x","main":"m.rhai"}"#), ("m.rhai", "fn a() { loop {} }")];
        let x = Ext::parse(M[0].1, Src::Mem(M)).unwrap();
        assert!(Scripts::new().run(&x, "a", Ctx::default()).is_err());
    }
}
