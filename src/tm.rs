//! Coloreado con gramáticas TextMate, las mismas que traen las extensiones de
//! VS Code. Se usa para los lenguajes que el editor no conoce de fábrica.
use crate::lang::{Span, Tok};
use fancy_regex::{Captures, Regex, RegexBuilder};
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

type Caps = Vec<(usize, Tok)>;
struct Re {
    src: String,
    re: OnceCell<Option<Regex>>,
}
impl Re {
    fn new(s: &str) -> Re {
        Re { src: s.into(), re: OnceCell::new() }
    }
    fn get(&self) -> Option<&Regex> {
        // Una expresión que no se entiende se ignora; el resto sigue coloreando.
        self.re.get_or_init(|| RegexBuilder::new(&self.src).oniguruma_mode(true).multi_line(true).backtrack_limit(200_000).build().ok()).as_ref()
    }
}
enum Rule {
    Match { re: Re, tok: Tok, caps: Caps },
    Block { re: Re, close: String, keep: bool, tok: Tok, inner: Tok, caps: Caps, close_caps: Caps, kids: Vec<usize>, last: bool },
    Group(Vec<usize>),
}
#[derive(Default)]
struct Engine {
    src: HashMap<String, Box<dyn Fn() -> Option<String>>>,
    rules: Vec<Rule>,
    /// "alcance#nombre" ya compilado.
    names: HashMap<String, usize>,
    json: HashMap<String, Rc<Value>>,
    flat: HashMap<usize, Rc<Vec<usize>>>,
    close: HashMap<String, Rc<Re>>,
    states: Vec<Rc<Vec<(usize, String)>>>,
    ids: HashMap<Rc<Vec<(usize, String)>>, u32>,
}
thread_local! { static E: RefCell<Engine> = RefCell::new(Engine::default()); }

pub fn reset() {
    E.with(|e| *e.borrow_mut() = Engine::default());
}
pub fn add(scope: &str, load: Box<dyn Fn() -> Option<String>>) {
    E.with(|e| e.borrow_mut().src.insert(scope.into(), load));
}

/// Traduce un alcance de TextMate al tipo de token del editor.
pub fn tok_of(name: &str) -> Tok {
    // Un nombre puede traer varios alcances; manda el último que signifique algo.
    for s in name.split_whitespace().rev() {
        let has = |p: &str| s == p || (s.starts_with(p) && s.as_bytes().get(p.len()) == Some(&b'.'));
        let t = if has("comment") || has("punctuation.definition.comment") {
            Tok::Com
        } else if has("string") || has("punctuation.definition.string") || has("constant.character") || has("markup.inline.raw") {
            Tok::Str
        } else if has("constant.numeric") {
            Tok::Num
        } else if has("constant") || has("support.constant") || has("variable.language") {
            Tok::Const
        } else if has("keyword.operator") && !has("keyword.operator.new") && !has("keyword.operator.expression") && !has("keyword.operator.word") && !has("keyword.operator.logical") {
            Tok::Op
        } else if has("keyword") || has("storage") {
            Tok::Kw
        } else if has("entity.name.function") || has("support.function") || has("entity.name.command") {
            Tok::Func
        } else if has("entity.name.tag") || has("punctuation.definition.tag") {
            Tok::Tag
        } else if has("entity.name.section") || has("markup.heading") {
            Tok::Head
        } else if has("entity.name") || has("support.type") || has("support.class") || has("entity.other.inherited-class") {
            Tok::Type
        } else if has("entity.other.attribute-name") || has("support.type.property-name") || has("meta.decorator") || has("meta.annotation") {
            Tok::Attr
        } else if has("variable.other") || has("variable.parameter") || has("variable") {
            Tok::Var
        } else {
            continue;
        };
        return t;
    }
    Tok::Text
}
fn caps_of(v: &Value) -> Caps {
    let mut c: Caps = v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, tok_of(v["name"].as_str()?)))).filter(|c| c.1 != Tok::Text).collect();
    c.sort_by_key(|c| c.0);
    c
}

impl Engine {
    fn grammar(&mut self, scope: &str) -> Option<Rc<Value>> {
        if let Some(v) = self.json.get(scope) {
            return Some(v.clone());
        }
        let v = Rc::new(crate::theme::jsonc(&self.src.get(scope)?()?)?);
        self.json.insert(scope.into(), v.clone());
        Some(v)
    }
    fn named(&mut self, scope: &str, name: &str) -> usize {
        let key = format!("{scope}#{name}");
        if let Some(i) = self.names.get(&key) {
            return *i;
        }
        // Se reserva antes de compilar: las reglas pueden incluirse a sí mismas.
        let id = self.rules.len();
        self.rules.push(Rule::Group(vec![]));
        self.names.insert(key, id);
        if let Some(g) = self.grammar(scope) {
            let r = if name.is_empty() { Rule::Group(self.list(scope, &g["patterns"])) } else { self.rule(scope, &g["repository"][name]) };
            self.rules[id] = r;
        }
        id
    }
    fn list(&mut self, scope: &str, v: &Value) -> Vec<usize> {
        let mut out = vec![];
        for p in v.as_array().into_iter().flatten() {
            if let Some(inc) = p["include"].as_str() {
                out.push(match inc.split_once('#') {
                    Some(("", n)) => self.named(scope, n),
                    Some((s, n)) => self.named(s, n),
                    None if inc.starts_with('$') => self.named(scope, ""),
                    None => self.named(inc, ""),
                });
            } else if p["disabled"] != 1 {
                let r = self.rule(scope, p);
                self.rules.push(r);
                out.push(self.rules.len() - 1);
            }
        }
        out
    }
    fn rule(&mut self, scope: &str, p: &Value) -> Rule {
        let s = |k: &str| p[k].as_str();
        let tok = tok_of(s("name").unwrap_or(""));
        if let Some(m) = s("match") {
            return Rule::Match { re: Re::new(m), tok, caps: caps_of(&p["captures"]) };
        }
        let (Some(b), Some(close)) = (s("begin"), s("end").or(s("while"))) else {
            if let Some(i) = s("include") {
                return Rule::Group(self.list(scope, &serde_json::json!([{ "include": i }])));
            }
            return Rule::Group(self.list(scope, &p["patterns"]));
        };
        let both = caps_of(&p["captures"]);
        let pick = |k: &str| if p[k].is_object() { caps_of(&p[k]) } else { both.clone() };
        let inner = match tok_of(s("contentName").unwrap_or("")) {
            Tok::Text => tok,
            t => t,
        };
        Rule::Block {
            re: Re::new(b),
            close: close.into(),
            keep: s("end").is_none(),
            tok,
            inner,
            caps: pick("beginCaptures"),
            close_caps: pick(if s("end").is_some() { "endCaptures" } else { "whileCaptures" }),
            last: p["applyEndPatternLast"] == 1 || p["applyEndPatternLast"] == true,
            kids: self.list(scope, &p["patterns"]),
        }
    }
    /// Reglas que pueden empezar dentro de otra, con los grupos ya abiertos.
    fn kids(&mut self, id: usize) -> Rc<Vec<usize>> {
        if let Some(v) = self.flat.get(&id) {
            return v.clone();
        }
        let mut out = vec![];
        let mut seen = std::collections::HashSet::new();
        let first = match &self.rules[id] {
            Rule::Group(k) | Rule::Block { kids: k, .. } => k.clone(),
            _ => vec![],
        };
        let mut todo: Vec<usize> = first.into_iter().rev().collect();
        while let Some(i) = todo.pop() {
            if seen.insert(i) {
                match &self.rules[i] {
                    Rule::Group(k) => todo.extend(k.iter().rev()),
                    _ => out.push(i),
                }
            }
        }
        let v = Rc::new(out);
        self.flat.insert(id, v.clone());
        v
    }
    fn close_re(&mut self, src: &str) -> Rc<Re> {
        if self.close.len() > 2000 {
            self.close.clear();
        }
        self.close.entry(src.into()).or_insert_with(|| Rc::new(Re::new(src))).clone()
    }
    fn id(&mut self, st: Vec<(usize, String)>) -> u32 {
        if st.is_empty() {
            return 0;
        }
        let st = Rc::new(st);
        if let Some(i) = self.ids.get(&st) {
            return *i;
        }
        self.states.push(st.clone());
        let i = self.states.len() as u32;
        self.ids.insert(st, i);
        i
    }
    fn line(&mut self, scope: &str, s: &str, st: u32) -> (Vec<Span>, u32) {
        let root = self.named(scope, "");
        let mut stack: Vec<(usize, String)> = if st == 0 { vec![] } else { self.states.get(st as usize - 1).map(|s| s.to_vec()).unwrap_or_default() };
        let text = format!("{s}\n");
        let text = text.as_str();
        let mut paint = vec![Tok::Text; text.len()];
        let fill = |p: &mut Vec<Tok>, a: usize, b: usize, t: Tok| {
            if t != Tok::Text && a < b {
                p[a..b].fill(t);
            }
        };
        let put = |p: &mut Vec<Tok>, m: &Captures<str>, tok: Tok, caps: &Caps| {
            let w = m.get(0).unwrap();
            fill(p, w.start(), w.end(), tok);
            for (i, t) in caps {
                if let Some(g) = m.get(*i) {
                    fill(p, g.start(), g.end(), *t);
                }
            }
        };
        let mut pos = 0;
        // Los bloques "while" siguen abiertos solo si cada línea cumple su condición.
        let mut i = 0;
        while i < stack.len() {
            if matches!(self.rules[stack[i].0], Rule::Block { keep: true, .. }) {
                let re = self.close_re(&stack[i].1);
                match re.get().and_then(|r| r.captures_from_pos(text, pos).ok().flatten()).filter(|m| m.get(0).unwrap().start() == pos) {
                    Some(m) => {
                        if let Rule::Block { close_caps, inner, .. } = &self.rules[stack[i].0] {
                            put(&mut paint, &m, *inner, close_caps);
                        }
                        pos = m.get(0).unwrap().end();
                    }
                    None => {
                        stack.truncate(i);
                        break;
                    }
                }
            }
            i += 1;
        }
        // Una regla que no aparece desde aquí tampoco aparecerá más adelante.
        let mut memo: HashMap<usize, Option<usize>> = HashMap::new();
        let mut steps = 0;
        while pos < text.len() && steps < 4 * text.len() + 50 {
            steps += 1;
            let top = stack.last().cloned();
            let kids = self.kids(top.as_ref().map(|t| t.0).unwrap_or(root));
            let inner = match top.as_ref().map(|t| &self.rules[t.0]) {
                Some(Rule::Block { inner, .. }) => *inner,
                _ => Tok::Text,
            };
            let mut best: Option<(usize, Option<usize>)> = None;
            let mut end_last = false;
            let close = match &top {
                Some((r, src)) if !matches!(self.rules[*r], Rule::Block { keep: true, .. }) => {
                    end_last = matches!(self.rules[*r], Rule::Block { last: true, .. });
                    Some(self.close_re(src))
                }
                _ => None,
            };
            let end_at = close.as_ref().and_then(|c| c.get()).and_then(|r| r.find_from_pos(text, pos).ok().flatten()).map(|m| m.start());
            if let Some(e) = end_at {
                best = Some((e, None));
            }
            for k in kids.iter() {
                let (Rule::Match { re, .. } | Rule::Block { re, .. }) = &self.rules[*k] else { continue };
                let at = match memo.get(k) {
                    Some(None) => None,
                    Some(Some(p)) if *p >= pos => Some(*p),
                    _ => {
                        let p = re.get().and_then(|r| r.find_from_pos(text, pos).ok().flatten()).map(|m| m.start());
                        memo.insert(*k, p);
                        p
                    }
                };
                if let Some(a) = at {
                    let wins = match best {
                        None => true,
                        Some((b, w)) => a < b || (a == b && w.is_none() && end_last),
                    };
                    if wins {
                        best = Some((a, Some(*k)));
                    }
                }
                if matches!(best, Some((p, Some(_))) if p == pos) {
                    break;
                }
            }
            let Some((at, who)) = best else {
                fill(&mut paint, pos, text.len(), inner);
                break;
            };
            fill(&mut paint, pos, at, inner);
            match who {
                None => {
                    let Some(m) = close.as_ref().and_then(|c| c.get()).and_then(|r| r.captures_from_pos(text, pos).ok().flatten()) else { break };
                    if let Rule::Block { tok, close_caps, .. } = &self.rules[top.unwrap().0] {
                        put(&mut paint, &m, *tok, close_caps);
                    }
                    stack.pop();
                    pos = m.get(0).unwrap().end();
                }
                Some(k) => {
                    let (Rule::Match { re, .. } | Rule::Block { re, .. }) = &self.rules[k] else { break };
                    let Some(m) = re.get().and_then(|r| r.captures_from_pos(text, pos).ok().flatten()) else { break };
                    let w = m.get(0).unwrap();
                    let (a, b) = (w.start(), w.end());
                    // Lo que envuelve a la regla se ve donde ella no pinta.
                    fill(&mut paint, a, b, inner);
                    match &self.rules[k] {
                        Rule::Match { tok, caps, .. } => {
                            put(&mut paint, &m, *tok, caps);
                            pos = b;
                            if a == b {
                                pos += text[b..].chars().next().map(char::len_utf8).unwrap_or(1);
                                fill(&mut paint, b, pos, inner);
                            }
                        }
                        Rule::Block { close, tok, caps, .. } => {
                            put(&mut paint, &m, *tok, caps);
                            let c = backrefs(close, &m);
                            let frame = (k, c);
                            if a == b && (stack.last() == Some(&frame) || stack.len() > 60) {
                                pos += text[b..].chars().next().map(char::len_utf8).unwrap_or(1);
                            } else {
                                stack.push(frame);
                                pos = b;
                            }
                        }
                        Rule::Group(_) => break,
                    }
                }
            }
        }
        let mut out: Vec<Span> = vec![];
        for (i, _) in s.char_indices() {
            let t = paint[i];
            match out.last_mut() {
                Some(l) if l.2 == t => {}
                _ => {
                    if let Some(l) = out.last_mut() {
                        l.1 = i;
                    }
                    out.push((i, s.len(), t));
                }
            }
        }
        (out, self.id(stack))
    }
}
/// El cierre puede repetir algo que capturó la apertura (\1), como en un heredoc.
fn backrefs(src: &str, m: &Captures<str>) -> String {
    if !src.contains('\\') {
        return src.into();
    }
    let mut out = String::new();
    let mut it = src.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.peek().and_then(|d| d.to_digit(10)) {
            Some(d) => {
                it.next();
                out.push_str(&fancy_regex::escape(m.get(d as usize).map(|g| g.as_str()).unwrap_or("")));
            }
            None => {
                out.push('\\');
                out.extend(it.next());
            }
        }
    }
    out
}
pub fn line(scope: &str, s: &str, st: u32) -> (Vec<Span>, u32) {
    if s.len() > 3000 {
        return (vec![], st);
    }
    E.with(|e| e.borrow_mut().line(scope, s, st))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Para probar gramáticas reales: TM_GRAMATICA=x.json TM_ARCHIVO=y cargo test real -- --nocapture
    #[test]
    fn real() {
        let (Ok(g), Ok(f)) = (std::env::var("TM_GRAMATICA"), std::env::var("TM_ARCHIVO")) else { return };
        let g = std::fs::read_to_string(g).unwrap();
        let scope = crate::theme::jsonc(&g).unwrap()["scopeName"].as_str().unwrap().to_string();
        add(&scope, Box::new(move || Some(g.clone())));
        let src = std::fs::read_to_string(f).unwrap();
        let (mut st, t, mut n) = (0, std::time::Instant::now(), HashMap::new());
        for l in src.lines() {
            let (v, e) = line(&scope, l, st);
            st = e;
            v.iter().for_each(|x| *n.entry(format!("{:?}", x.2)).or_insert(0) += 1);
        }
        println!("{} líneas en {:?}, estado final {st}: {n:?}", src.lines().count(), t.elapsed());
        E.with(|e| {
            let e = e.borrow();
            for r in &e.rules {
                if let Rule::Match { re, .. } | Rule::Block { re, .. } = r {
                    if let Some(None) = re.re.get() {
                        println!("no se entiende: {} {:?}", re.src, RegexBuilder::new(&re.src).oniguruma_mode(true).multi_line(true).build().err());
                    }
                }
            }
        });
    }
    #[test]
    fn gramatica_con_bloques_inclusiones_y_referencias() {
        let g = r##"{"scopeName":"source.x","patterns":[{"include":"#todo"}],"repository":{
          "todo":{"patterns":[{"include":"#com"},{"include":"#str"},{"include":"#doc"},{"match":"\\b(fn)\\s+(\\w+)","captures":{"1":{"name":"keyword.other"},"2":{"name":"entity.name.function"}}}]},
          "com":{"begin":"/\\*","end":"\\*/","name":"comment.block","patterns":[{"include":"#com"}]},
          "str":{"begin":"\"","end":"\"","name":"string.quoted","patterns":[{"match":"\\\\.","name":"constant.numeric"}]},
          "doc":{"begin":"<<(\\w+)","end":"^\\1$","contentName":"string.unquoted"}}}"##;
        reset();
        add("source.x", Box::new(move || Some(g.into())));
        let run = |s: &str, st| line("source.x", s, st);
        let (v, st) = run("fn año \"a\\\"b\" /* x /* y */", 0);
        let got: Vec<(&str, Tok)> = v.iter().filter(|x| x.2 != Tok::Text).map(|x| (&"fn año \"a\\\"b\" /* x /* y */"[x.0..x.1], x.2)).collect();
        assert_eq!(got, vec![("fn", Tok::Kw), ("año", Tok::Func), ("\"a", Tok::Str), ("\\\"", Tok::Num), ("b\"", Tok::Str), ("/* x /* y */", Tok::Com)]);
        assert_ne!(st, 0);
        assert_eq!(run("fin */ fn", st).1, 0);
        let (_, a) = run("<<FIN", 0);
        let (v, b) = run("fn no", a);
        assert_eq!((v[0].2, a), (Tok::Str, b));
        assert_eq!(run("FIN", b).1, 0);
    }
}
