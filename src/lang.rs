//! Lenguajes y coloreado. Cada línea se colorea sola a partir de un estado
//! pequeño, así que abrir un archivo no obliga a recorrerlo entero.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    Text,
    Kw,
    Type,
    Str,
    Num,
    Com,
    Func,
    Const,
    Op,
    Tag,
    Attr,
    Head,
    Var,
}
pub const TOKS: usize = 13;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Code,
    Markup,
    Css,
    Json,
    Conf,
    Markdown,
    Diff,
    Plain,
    /// Coloreado con la gramática de una extensión de VS Code.
    Grammar,
}
#[derive(Debug)]
pub struct Lang {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    pub line: Vec<String>,
    pub block: Option<(String, String)>,
    quotes: String,
    multi: Vec<(String, String, Tok)>,
    kw: HashMap<String, Tok>,
    nocase: bool,
    idx: u32,
    scope: String,
}
impl Lang {
    pub fn words(&self) -> impl Iterator<Item = &String> {
        self.kw.keys()
    }
}

struct Spec {
    id: &'static str,
    name: &'static str,
    mode: Mode,
    /// Extensiones, y nombres completos con "=" delante.
    files: &'static str,
    line: &'static str,
    block: &'static str,
    quotes: &'static str,
    multi: &'static str,
    kw: &'static str,
    ty: &'static str,
    cs: &'static str,
}
const fn code(id: &'static str, name: &'static str, files: &'static str, kw: &'static str, ty: &'static str, cs: &'static str) -> Spec {
    Spec { id, name, mode: Mode::Code, files, line: "//", block: "/* */", quotes: "\"'", multi: "", kw, ty, cs }
}
const JSKW: &str = "async await break case catch class const continue debugger default delete do else export extends finally for from function get if import in instanceof let new of return set static super switch this throw try typeof var void while with yield";
static SPECS: &[Spec] = &[
    Spec { id: "text", name: "Texto", mode: Mode::Plain, files: "txt log", line: "", block: "", quotes: "", multi: "", kw: "", ty: "", cs: "" },
    Spec { quotes: "\"", ..code("rust", "Rust", "rs", "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return static struct super trait type unsafe use where while", "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize Self", "true false None Some Ok Err self") },
    Spec { multi: "` `", ..code("javascript", "JavaScript", "js mjs cjs jsx", JSKW, "", "true false null undefined NaN Infinity") },
    Spec { multi: "` `", ..code("typescript", "TypeScript", "ts tsx mts cts", "abstract any as async await break case catch class const constructor continue declare default delete do else enum export extends finally for from function get if implements import in infer instanceof interface is keyof let namespace new of private protected public readonly return satisfies set static super switch this throw try type typeof var void while yield", "string number boolean object unknown never bigint symbol", "true false null undefined NaN") },
    Spec { line: "#", block: "", multi: "\"\"\" \"\"\" ''' '''", ..code("python", "Python", "py pyw pyi ino.py =SConstruct", "and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield", "int float str bool list dict set tuple bytes object", "True False None self cls") },
    Spec { multi: "` `", ..code("go", "Go", "go", "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var", "bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr any", "true false nil iota") },
    code("c", "C", "c h", "auto break case const continue default do else enum extern for goto if inline register restrict return sizeof static struct switch typedef union volatile while", "char double float int long short signed unsigned void bool size_t uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t", "true false NULL"),
    code("cpp", "C++", "cpp cc cxx hpp hh hxx", "alignas alignof auto break case catch class concept const consteval constexpr const_cast continue co_await co_return co_yield decltype default delete do dynamic_cast else enum explicit export extern final for friend goto if inline mutable namespace new noexcept operator override private protected public reinterpret_cast requires return sizeof static static_assert static_cast struct switch template this throw try typedef typename union using virtual volatile while", "char double float int long short signed unsigned void bool size_t uint8_t uint16_t uint32_t uint64_t int8_t int16_t int32_t int64_t", "true false nullptr NULL"),
    code("arduino", "Arduino", "ino pde", "break case class const continue default do else enum for if new private public return static struct switch typedef volatile while", "boolean bool byte char double float int long short signed unsigned void word String size_t uint8_t uint16_t uint32_t", "true false HIGH LOW INPUT OUTPUT INPUT_PULLUP LED_BUILTIN NULL"),
    code("java", "Java", "java", "abstract assert break case catch class continue default do else enum extends final finally for if implements import instanceof interface native new package private protected public record return static super switch synchronized this throw throws transient try var volatile while yield", "boolean byte char double float int long short void", "true false null"),
    Spec { multi: "\"\"\" \"\"\"", ..code("kotlin", "Kotlin", "kt kts", "as break by catch class companion constructor continue data do else enum finally for fun if import in init interface internal is lateinit object open override package private protected public return sealed super suspend this throw try typealias val var when where while", "", "true false null it") },
    code("csharp", "C#", "cs", "abstract as async await base break case catch class const continue default delegate do else enum event explicit extern finally fixed for foreach get if implicit in interface internal is lock namespace new operator out override params private protected public readonly record ref return sealed set sizeof static struct switch this throw try typeof unsafe using var virtual volatile where while yield", "bool byte char decimal double float int long object sbyte short string uint ulong ushort void", "true false null"),
    Spec { line: "// #", ..code("php", "PHP", "php", "abstract and array as break case catch class clone const continue declare default do echo else elseif empty extends final finally fn for foreach function global if implements include include_once instanceof interface isset match namespace new or print private protected public readonly require require_once return static switch throw trait try unset use var while xor yield", "int float string bool void mixed", "true false null TRUE FALSE NULL") },
    Spec { line: "#", block: "", ..code("ruby", "Ruby", "rb rake gemspec =Gemfile =Rakefile", "alias and begin break case class def do else elsif end ensure for if in module next not or redo require rescue retry return super then undef unless until when while yield attr_accessor attr_reader puts", "", "true false nil self") },
    Spec { line: "--", block: "--[[ ]]", multi: "[[ ]]", ..code("lua", "Lua", "lua", "and break do else elseif end for function goto if in local not or repeat return then until while", "", "true false nil self") },
    Spec { line: "#", block: "", multi: "", ..code("shellscript", "Shell", "sh bash zsh fish ps1 =.bashrc =.zshrc =.profile =.bash_profile", "alias break case continue do done elif else esac eval exec exit export fi for function if in local read readonly return set shift source then trap unset until while cd echo", "", "true false") },
    Spec { line: "--", quotes: "'\"", ..code("sql", "SQL", "sql", "add all alter and as asc begin between by case check column commit constraint create cross database default delete desc distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not on or order outer primary references returning right rollback select set table then transaction trigger union unique update using values view when where with", "bigint boolean char date decimal float int integer json jsonb numeric real serial text timestamp uuid varchar", "true false null") },
    code("swift", "Swift", "swift", "as async await break case catch class continue default defer do else enum extension fileprivate final for func guard if import in init inout internal is lazy let mutating open operator override private protocol public repeat return self static struct subscript super switch throw throws try typealias var weak where while", "", "true false nil"),
    code("dart", "Dart", "dart", "abstract as assert async await break case catch class const continue default do dynamic else enum export extends extension factory final finally for get if implements import in is late library mixin new on operator part required rethrow return set static super switch this throw try typedef var while with yield", "int double num bool void", "true false null"),
    Spec { block: "", ..code("zig", "Zig", "zig zon", "align and asm async await break catch comptime const continue defer else enum errdefer error export extern fn for if inline noalias or orelse packed pub resume return struct suspend switch test threadlocal try union unreachable usingnamespace var volatile while", "bool f32 f64 i8 i16 i32 i64 isize u8 u16 u32 u64 usize void type anytype anyerror", "true false null undefined") },
    Spec { quotes: "'\"", block: "(* *)", ..code("st", "Texto estructurado (PLC)", "st scl iecst", "and array at begin by case configuration constant do else elsif end_case end_for end_function end_function_block end_if end_program end_repeat end_struct end_type end_var end_while exit for function function_block if mod not of or program repeat retain return struct then to type until var var_global var_in_out var_input var_output var_temp while xor", "bool byte word dword sint int dint lint usint uint udint real lreal time date string ton tof tp ctu ctd ctud r_trig f_trig sr rs", "true false") },
    Spec { multi: "` `", ..code("rhai", "Rhai", "rhai", "as break catch const continue do else export fn for if import in let loop private return switch throw try until while", "", "true false this") },
    Spec { block: "", quotes: "\"", multi: "\"\"\" \"\"\"", ..code("blood", "Blood", "blood", "break catch const continue defer derive else enum ensures errdefer extern fail fails fn for fork if impl in is layer let linear loop match move mut namespace needs priv provide pub requires return scope service shareable struct test trait try type view where while assert", "bool f32 f64 i8 i16 i32 i64 str u8 u16 u32 u64 Vec Option Result Map Set Box", "true false") },
    Spec { mode: Mode::Conf, line: "#", block: "", ..code("toml", "TOML", "toml =Cargo.lock =poetry.lock", "", "", "true false") },
    Spec { mode: Mode::Conf, line: "#", block: "", ..code("yaml", "YAML", "yml yaml", "", "", "true false null yes no on off") },
    Spec { mode: Mode::Conf, line: "# ;", block: "", ..code("ini", "Configuración", "ini cfg conf env properties editorconfig =.env =.gitignore =.gitconfig =.dockerignore =.editorconfig =.npmrc", "", "", "true false") },
    Spec { line: "#", block: "", ..code("dockerfile", "Dockerfile", "dockerfile =Dockerfile =Containerfile", "FROM AS RUN CMD LABEL EXPOSE ENV ADD COPY ENTRYPOINT VOLUME USER WORKDIR ARG ONBUILD STOPSIGNAL HEALTHCHECK SHELL", "", "") },
    Spec { line: "#", block: "", ..code("makefile", "Makefile", "mk =Makefile =makefile =GNUmakefile", "ifeq ifneq ifdef ifndef else endif include define endef export .PHONY", "", "") },
    Spec { line: "#", block: "", ..code("cmake", "CMake", "cmake =CMakeLists.txt", "if else elseif endif foreach endforeach while endwhile function endfunction macro endmacro set include project add_executable add_library target_link_libraries find_package", "", "ON OFF TRUE FALSE") },
    Spec { mode: Mode::Json, ..code("json", "JSON", "json jsonc json5 webmanifest ipynb =.babelrc =.prettierrc =.eslintrc", "", "", "true false null") },
    Spec { mode: Mode::Css, line: "", ..code("css", "CSS", "css", "", "", "") },
    Spec { mode: Mode::Css, ..code("scss", "SCSS", "scss sass less", "", "", "") },
    Spec { mode: Mode::Markup, line: "", block: "<!-- -->", ..code("html", "HTML", "html htm xhtml astro", "", "", "") },
    Spec { mode: Mode::Markup, line: "", block: "<!-- -->", ..code("vue", "Vue", "vue svelte", "", "", "") },
    Spec { mode: Mode::Markup, line: "", block: "<!-- -->", ..code("xml", "XML", "xml svg xsl plist csproj", "", "", "") },
    Spec { mode: Mode::Markdown, line: "", block: "<!-- -->", quotes: "", ..code("markdown", "Markdown", "md markdown mdx =README =LICENSE", "", "", "") },
    Spec { mode: Mode::Diff, line: "", block: "", quotes: "", ..code("diff", "Diff", "diff patch", "", "", "") },
];

fn build(s: &Spec, idx: u32) -> Lang {
    let words = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let nocase = matches!(s.id, "sql" | "st");
    let mut kw = HashMap::new();
    for (list, t) in [(s.kw, Tok::Kw), (s.ty, Tok::Type), (s.cs, Tok::Const)] {
        for w in list.split_whitespace() {
            kw.insert(w.to_string(), t);
        }
    }
    let b = words(s.block);
    let m = words(s.multi);
    let block = (b.len() == 2).then(|| (b[0].clone(), b[1].clone()));
    let mut multi: Vec<(String, String, Tok)> = block.iter().map(|(a, b)| (a.clone(), b.clone(), Tok::Com)).collect();
    multi.extend(m.chunks(2).map(|c| (c[0].clone(), c[1].clone(), Tok::Str)));
    Lang { id: s.id.into(), name: s.name.into(), mode: s.mode, line: words(s.line), block, quotes: s.quotes.into(), multi, kw, nocase, idx, scope: String::new() }
}

thread_local! {
    static CACHE: RefCell<HashMap<u32, Rc<Lang>>> = RefCell::new(HashMap::new());
    static EXTRA: RefCell<Vec<(Vec<String>, u32)>> = const { RefCell::new(Vec::new()) };
}
fn by_idx(i: u32) -> Rc<Lang> {
    if let Some(l) = CACHE.with(|c| c.borrow().get(&i).cloned()) {
        return l;
    }
    let l = Rc::new(build(&SPECS[i as usize], i));
    CACHE.with(|c| c.borrow_mut().insert(i, l.clone()));
    l
}
fn find_idx(name: &str) -> Option<u32> {
    let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    let full = format!("={name}");
    if let Some(i) = EXTRA.with(|e| e.borrow().iter().rev().find(|(f, _)| f.contains(&ext) || f.contains(&full)).map(|x| x.1)) {
        return Some(i);
    }
    let by = |f: &dyn Fn(&str) -> bool| SPECS.iter().position(|s| s.files.split(' ').any(f)).map(|i| i as u32);
    by(&|f| f == full).or_else(|| if ext.is_empty() { None } else { by(&|f| f == ext) }).or_else(|| if name.starts_with(".env") { by_id("ini") } else { None })
}
fn by_id(id: &str) -> Option<u32> {
    let id = match id {
        "js" | "jsx" | "node" => "javascript",
        "ts" | "tsx" => "typescript",
        "py" => "python",
        "rs" => "rust",
        "sh" | "bash" | "shell" | "zsh" | "console" => "shellscript",
        "yml" => "yaml",
        "c++" => "cpp",
        "md" => "markdown",
        x => x,
    };
    SPECS.iter().position(|s| s.id == id).map(|i| i as u32)
}
pub fn for_file(p: Option<&Path>, first: &str) -> Rc<Lang> {
    let name = p.and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut i = find_idx(&name);
    if i.is_none() && first.starts_with("#!") {
        i = ["python", "node", "ruby", "lua", "php", "sh"].iter().find(|x| first.contains(**x)).and_then(|x| by_id(x));
    }
    by_idx(i.unwrap_or(0))
}
/// Registra un lenguaje traído por una extensión.
pub fn add(id: &str, name: &str, files: Vec<String>, line: Vec<String>, block: Option<(String, String)>, quotes: &str, words: Vec<(String, Tok)>) {
    let idx = CACHE.with(|c| c.borrow().keys().copied().max().unwrap_or(0)).max(SPECS.len() as u32) + 1;
    let multi = block.iter().map(|(a, b)| (a.clone(), b.clone(), Tok::Com)).collect();
    let l = Lang { id: id.into(), name: name.into(), mode: Mode::Code, line, block, quotes: quotes.into(), multi, kw: words.into_iter().collect(), nocase: false, idx, scope: String::new() };
    CACHE.with(|c| c.borrow_mut().insert(idx, Rc::new(l)));
    EXTRA.with(|e| e.borrow_mut().push((files, idx)));
}

/// Registra un lenguaje de una extensión de VS Code, coloreado con su gramática.
pub fn add_grammar(id: &str, name: &str, files: Vec<String>, line: Vec<String>, block: Option<(String, String)>, scope: &str) {
    // Los lenguajes que ya trae el editor se quedan con su coloreado, que es más rápido.
    let files: Vec<String> = files.into_iter().filter(|f| !SPECS.iter().any(|s| s.files.split(' ').any(|x| x == f))).collect();
    if files.is_empty() {
        return;
    }
    let idx = CACHE.with(|c| c.borrow().keys().copied().max().unwrap_or(0)).max(SPECS.len() as u32) + 1;
    let l = Lang { id: id.into(), name: name.into(), mode: Mode::Grammar, line, block, quotes: String::new(), multi: vec![], kw: HashMap::new(), nocase: false, idx, scope: scope.into() };
    CACHE.with(|c| c.borrow_mut().insert(idx, Rc::new(l)));
    EXTRA.with(|e| e.borrow_mut().push((files, idx)));
}
/// Olvida los lenguajes de extensiones, antes de volver a cargarlas.
pub fn clear_extra() {
    EXTRA.with(|e| e.borrow_mut().clear());
}

pub type Span = (usize, usize, Tok);
/// Colorea una línea. `st` es el estado que dejó la anterior.
pub fn line(l: &Lang, s: &str, st: u32) -> (Vec<Span>, u32) {
    if s.len() > 20_000 {
        return (vec![], st);
    }
    let mut out = vec![];
    let end = match l.mode {
        Mode::Plain => 0,
        Mode::Grammar => {
            let (v, e) = crate::tm::line(&l.scope, s, st);
            out = v;
            e
        }
        Mode::Code | Mode::Json => scan(l, s, 0, st, &mut out),
        Mode::Conf => conf(l, s, st, &mut out),
        Mode::Css => css(l, s, 0, st, &mut out),
        Mode::Markup => markup(s, st, &mut out),
        Mode::Markdown => markdown(s, st, &mut out),
        Mode::Diff => {
            let t = match s.as_bytes().first() {
                Some(b'+') => Tok::Str,
                Some(b'-') => Tok::Tag,
                Some(b'@') => Tok::Func,
                Some(b'd') | Some(b'i') => Tok::Kw,
                _ => Tok::Text,
            };
            out.push((0, s.len(), t));
            0
        }
    };
    (out, end)
}
fn clen(s: &str, i: usize) -> usize {
    s[i..].chars().next().map(char::len_utf8).unwrap_or(1)
}
/// Fin de una cadena que empieza en `i` con la comilla `q`.
fn string_end(s: &str, i: usize, q: char) -> usize {
    let mut esc = false;
    for (j, c) in s[i + q.len_utf8()..].char_indices() {
        if esc {
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == q {
            return i + q.len_utf8() + j + c.len_utf8();
        }
    }
    s.len()
}
fn word_end(s: &str, i: usize) -> usize {
    s[i..].find(|c: char| !(c.is_alphanumeric() || c == '_')).map(|n| i + n).unwrap_or(s.len())
}
fn scan(l: &Lang, s: &str, from: usize, st: u32, out: &mut Vec<Span>) -> u32 {
    let mut i = from;
    if st > 0 {
        let Some((_, close, t)) = l.multi.get(st as usize - 1) else { return 0 };
        match find_close(s, i, close, *t) {
            Some(e) => {
                out.push((i, e, *t));
                i = e;
            }
            None => {
                out.push((i, s.len(), *t));
                return st;
            }
        }
    }
    let conf = l.mode == Mode::Conf;
    'next: while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if c.is_whitespace() {
            i += c.len_utf8();
            continue;
        }
        for (n, (open, close, t)) in l.multi.iter().enumerate() {
            if s[i..].starts_with(open.as_str()) {
                match find_close(s, i + open.len(), close, *t) {
                    Some(e) => {
                        out.push((i, e, *t));
                        i = e;
                        continue 'next;
                    }
                    None => {
                        out.push((i, s.len(), *t));
                        return n as u32 + 1;
                    }
                }
            }
        }
        let prev_space = i == 0 || s[..i].ends_with(|c: char| c.is_whitespace() || c == ';');
        for m in &l.line {
            // En shell y YAML, "#" solo comenta si va precedido de espacio.
            if s[i..].starts_with(m.as_str()) && (m != "#" || prev_space) {
                out.push((i, s.len(), Tok::Com));
                return 0;
            }
        }
        if c == '#' && matches!(l.id.as_str(), "c" | "cpp" | "arduino" | "csharp") {
            let e = word_end(s, i + 1);
            out.push((i, e, Tok::Kw));
            if let Some(p) = s[e..].find('<') {
                out.push((e + p, s.len(), Tok::Str));
                return 0;
            }
            i = e;
            continue;
        }
        if c == '\'' && l.id == "rust" {
            // 'a' es un carácter; 'a a secas es una vida.
            let r = &s[i + 1..];
            let n = if r.starts_with('\\') { string_end(s, i, '\'') - i } else {
                let k = r.chars().next().map(char::len_utf8).unwrap_or(0);
                if r[k..].starts_with('\'') { k + 2 } else { 0 }
            };
            let (e, t) = if n > 0 { (i + n, Tok::Str) } else { (word_end(s, i + 1), Tok::Attr) };
            out.push((i, e, t));
            i = e;
            continue;
        }
        if l.quotes.contains(c) {
            let e = string_end(s, i, c);
            let key = l.mode == Mode::Json && s[e..].trim_start().starts_with(':');
            out.push((i, e, if key { Tok::Attr } else { Tok::Str }));
            i = e;
            continue;
        }
        if c.is_ascii_digit() {
            let e = s[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')).map(|n| i + n).unwrap_or(s.len());
            // "0..10" son dos números, no uno.
            let e = s[i..e].find("..").map(|n| i + n).unwrap_or(e);
            out.push((i, e, Tok::Num));
            i = e;
            continue;
        }
        if c == '$' && matches!(l.id.as_str(), "shellscript" | "php" | "makefile" | "dockerfile" | "cmake") {
            let e = if s[i + 1..].starts_with('{') { s[i..].find('}').map(|n| i + n + 1).unwrap_or(s.len()) } else { word_end(s, i + 1) };
            out.push((i, e.max(i + 1), Tok::Var));
            i = e.max(i + 1);
            continue;
        }
        if c == '@' || (c == '#' && l.id == "rust" && s[i..].starts_with("#[")) {
            let e = if c == '#' { s[i..].find(']').map(|n| i + n + 1).unwrap_or(s.len()) } else { word_end(s, i + 1) };
            out.push((i, e.max(i + 1), Tok::Attr));
            i = e.max(i + 1);
            continue;
        }
        if c.is_alphabetic() || c == '_' || (c == '.' && l.id == "makefile") {
            let e = word_end(s, i + c.len_utf8());
            let w = &s[i..e];
            let k = if l.nocase { l.kw.get(&w.to_lowercase()) } else { l.kw.get(w) };
            let field = s[..i].ends_with('.') && !s[..i].ends_with("..");
            let rest = &s[e..];
            let t = match k {
                Some(t) if !field => *t,
                _ if conf => Tok::Text,
                _ if rest.starts_with('(') || (l.id == "rust" && rest.starts_with('!') && !rest.starts_with("!=")) => Tok::Func,
                _ if c.is_uppercase() && w.len() > 1 && w.chars().all(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit()) => Tok::Const,
                _ if c.is_uppercase() && l.mode == Mode::Code => Tok::Type,
                _ if field => Tok::Var,
                _ => Tok::Text,
            };
            out.push((i, e, t));
            i = e;
            continue;
        }
        let e = i + c.len_utf8();
        if c.is_ascii_punctuation() && !"()[]{},;.".contains(c) {
            out.push((i, e, Tok::Op));
        }
        i = e;
    }
    0
}
fn find_close(s: &str, from: usize, close: &str, t: Tok) -> Option<usize> {
    let mut i = from;
    while i < s.len() {
        if t == Tok::Str && s[i..].starts_with('\\') {
            i += 1;
            if i < s.len() {
                i += clen(s, i);
            }
            continue;
        }
        if s[i..].starts_with(close) {
            return Some(i + close.len());
        }
        i += clen(s, i);
    }
    None
}
fn conf(l: &Lang, s: &str, st: u32, out: &mut Vec<Span>) -> u32 {
    let t = s.trim_start();
    let n = s.len() - t.len();
    if t.starts_with('[') && l.id != "yaml" {
        let e = s.rfind(']').map(|x| x + 1).unwrap_or(s.len());
        out.push((n, e, Tok::Head));
        return scan(l, s, e, 0, out);
    }
    if l.line.iter().any(|m| t.starts_with(m.as_str())) {
        out.push((n, s.len(), Tok::Com));
        return 0;
    }
    let mut from = 0;
    let sep = if l.id == "yaml" { s.find(": ").or_else(|| s.trim_end().strip_suffix(':').map(str::len)) } else { s.find('=') };
    if let Some(p) = sep {
        let dash = if t.starts_with("- ") { n + 2 } else { n };
        if dash <= p && !s[dash..p].contains(" #") {
            out.push((dash, p, Tok::Attr));
            out.push((p, p + 1, Tok::Op));
            from = p + 1;
        }
    }
    scan(l, s, from, st, out)
}
fn css(l: &Lang, s: &str, from: usize, st: u32, out: &mut Vec<Span>) -> u32 {
    // bit 0: dentro de un comentario; el resto: profundidad de llaves.
    let mut depth = st >> 1;
    let mut i = from;
    if st & 1 == 1 {
        match s[i..].find("*/") {
            Some(p) => {
                out.push((i, i + p + 2, Tok::Com));
                i += p + 2;
            }
            None => {
                out.push((i, s.len(), Tok::Com));
                return st;
            }
        }
    }
    let mut value = false;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        let r = &s[i..];
        if r.starts_with("/*") {
            match r[2..].find("*/") {
                Some(p) => {
                    out.push((i, i + p + 4, Tok::Com));
                    i += p + 4;
                }
                None => {
                    out.push((i, s.len(), Tok::Com));
                    return depth << 1 | 1;
                }
            }
            continue;
        }
        if r.starts_with("//") && !l.line.is_empty() {
            out.push((i, s.len(), Tok::Com));
            break;
        }
        let ident = |i: usize| s[i..].find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).map(|n| i + n).unwrap_or(s.len());
        match c {
            '{' => {
                depth += 1;
                value = false;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                value = false;
            }
            ';' => value = false,
            ':' if depth > 0 => value = true,
            '"' | '\'' => {
                let e = string_end(s, i, c);
                out.push((i, e, Tok::Str));
                i = e;
                continue;
            }
            '@' => {
                let e = ident(i + 1);
                out.push((i, e, Tok::Kw));
                i = e;
                continue;
            }
            '#' | '.' if !value && i + 1 < s.len() => {
                let e = ident(i + 1);
                out.push((i, e, Tok::Type));
                i = e.max(i + 1);
                continue;
            }
            '#' => {
                let e = ident(i + 1);
                out.push((i, e, Tok::Num));
                i = e;
                continue;
            }
            _ if c.is_ascii_digit() => {
                let e = r.find(|c: char| !(c.is_alphanumeric() || c == '.' || c == '%')).map(|n| i + n).unwrap_or(s.len());
                out.push((i, e, Tok::Num));
                i = e;
                continue;
            }
            _ if c.is_alphabetic() || c == '-' || c == '_' => {
                let e = ident(i).max(i + 1);
                let rest = s[e..].trim_start();
                let t = if s[e..].starts_with('(') {
                    Tok::Func
                } else if r.starts_with("--") {
                    Tok::Var
                } else if value {
                    Tok::Const
                } else if depth > 0 && rest.starts_with(':') {
                    Tok::Attr
                } else {
                    Tok::Tag
                };
                out.push((i, e, t));
                i = e;
                continue;
            }
            _ => {}
        }
        i += c.len_utf8();
    }
    depth << 1
}
// Estados de HTML: 0 texto, 1 comentario, 2 dentro de una etiqueta,
// 3 y 4 etiqueta <script>/<style> abierta, 0x100+ JS dentro, 0x10000+ CSS dentro.
fn markup(s: &str, st: u32, out: &mut Vec<Span>) -> u32 {
    let mut st = st;
    let mut i = 0;
    loop {
        if st >= 0x100 {
            let is_css = st >= 0x10000;
            let close = if is_css { "</style" } else { "</script" };
            let stop = s[i..].find(close).map(|p| i + p);
            let seg = &s[..stop.unwrap_or(s.len())];
            let end = if is_css {
                css(&by_idx(by_id("css").unwrap()), seg, i, st - 0x10000, out) + 0x10000
            } else {
                scan(&by_idx(by_id("javascript").unwrap()), seg, i, st - 0x100, out) + 0x100
            };
            match stop {
                Some(p) => {
                    i = p;
                    st = 0;
                }
                None => return end,
            }
        }
        if i >= s.len() {
            return st;
        }
        if st == 1 {
            match s[i..].find("-->") {
                Some(p) => {
                    out.push((i, i + p + 3, Tok::Com));
                    i += p + 3;
                    st = 0;
                }
                None => {
                    out.push((i, s.len(), Tok::Com));
                    return 1;
                }
            }
            continue;
        }
        if st == 0 {
            let r = &s[i..];
            let Some(p) = r.find(['<', '&']) else { return 0 };
            i += p;
            let r = &s[i..];
            if r.starts_with('&') {
                let e = r.find(';').filter(|n| *n < 10).map(|n| i + n + 1).unwrap_or(i + 1);
                out.push((i, e, Tok::Const));
                i = e;
            } else if r.starts_with("<!--") {
                st = 1;
            } else {
                let e = r[1..].find(|c: char| !(c.is_alphanumeric() || "/!?-:._".contains(c))).map(|n| i + 1 + n).unwrap_or(s.len());
                out.push((i, e, if e == i + 1 { Tok::Op } else { Tok::Tag }));
                st = match &s[i + 1..e] {
                    "" => 0,
                    "script" => 3,
                    "style" => 4,
                    _ => 2,
                };
                i = e;
            }
            continue;
        }
        let c = s[i..].chars().next().unwrap();
        match c {
            '>' => {
                out.push((i, i + 1, Tok::Tag));
                st = match st {
                    3 => 0x100,
                    4 => 0x10000,
                    _ => 0,
                };
                i += 1;
            }
            '/' => {
                out.push((i, i + 1, Tok::Tag));
                i += 1;
            }
            '"' | '\'' => {
                let e = s[i + 1..].find(c).map(|n| i + n + 2).unwrap_or(s.len());
                out.push((i, e, Tok::Str));
                i = e;
            }
            '=' => {
                out.push((i, i + 1, Tok::Op));
                i += 1;
            }
            _ if c.is_whitespace() => i += c.len_utf8(),
            _ => {
                let e = s[i..].find(|c: char| c.is_whitespace() || "=>/\"'".contains(c)).map(|n| i + n).unwrap_or(s.len()).max(i + c.len_utf8());
                out.push((i, e, Tok::Attr));
                i = e;
            }
        }
    }
}
// Estados de Markdown: 0 normal, 1 bloque de código sin lenguaje,
// (lenguaje + 1) << 20 | estado interno para un bloque con lenguaje.
fn markdown(s: &str, st: u32, out: &mut Vec<Span>) -> u32 {
    let t = s.trim_start();
    if t.starts_with("```") || t.starts_with("~~~") {
        out.push((0, s.len(), Tok::Com));
        if st != 0 {
            return 0;
        }
        let id = t[3..].trim().split([' ', ',', '{']).next().unwrap_or("").to_lowercase();
        return match by_id(&id).filter(|i| !matches!(SPECS[*i as usize].mode, Mode::Markdown | Mode::Markup)) {
            Some(i) => (i + 1) << 20,
            None => 1,
        };
    }
    if st == 1 {
        out.push((0, s.len(), Tok::Str));
        return 1;
    }
    if st > 1 {
        let l = by_idx((st >> 20) - 1);
        let (sp, e) = line(&l, s, st & 0xfffff);
        out.extend(sp);
        return (l.idx + 1) << 20 | (e & 0xfffff);
    }
    let n = s.len() - t.len();
    if t.starts_with('#') {
        out.push((n, s.len(), Tok::Head));
        return 0;
    }
    let mut i = n;
    if t.starts_with('>') {
        out.push((n, s.len(), Tok::Com));
        return 0;
    }
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        out.push((n, n + 1, Tok::Kw));
        i = n + 2;
    } else if let Some(d) = t.find(". ").filter(|d| *d > 0 && t[..*d].bytes().all(|b| b.is_ascii_digit())) {
        out.push((n, n + d + 1, Tok::Kw));
        i = n + d + 2;
    }
    while i < s.len() {
        let r = &s[i..];
        let mut hit = false;
        for (d, k) in [("`", Tok::Str), ("**", Tok::Type), ("__", Tok::Type), ("*", Tok::Attr)] {
            if let Some(p) = r.strip_prefix(d).and_then(|x| x.find(d)).filter(|p| *p > 0) {
                let e = i + p + d.len() * 2;
                out.push((i, e, k));
                i = e;
                hit = true;
                break;
            }
        }
        if hit {
            continue;
        }
        if r.starts_with('[') {
            if let Some(m) = r.find("](") {
                if let Some(e) = r[m..].find(')') {
                    out.push((i, i + m + 1, Tok::Func));
                    out.push((i + m + 1, i + m + e + 1, Tok::Com));
                    i += m + e + 1;
                    continue;
                }
            }
        }
        i += clen(s, i);
    }
    0
}

/// Nombre definido en esta línea (función, clase, título), para el buscador de símbolos.
pub fn symbol(l: &Lang, s: &str, spans: &[Span]) -> Option<String> {
    if l.mode == Mode::Markdown {
        return spans.first().filter(|x| x.2 == Tok::Head).map(|x| s[x.0..x.1].to_string());
    }
    let defs = ["fn", "func", "function", "def", "class", "struct", "enum", "trait", "interface", "impl", "type", "module", "mod", "fun", "function_block", "program"];
    for (i, a) in spans.iter().enumerate() {
        if a.2 == Tok::Kw && defs.contains(&s[a.0..a.1].to_lowercase().as_str()) {
            let b = spans[i + 1..].iter().find(|b| matches!(b.2, Tok::Func | Tok::Type | Tok::Text | Tok::Const))?;
            return Some(format!("{} {}", &s[a.0..a.1], &s[b.0..b.1]));
        }
    }
    if matches!(l.id.as_str(), "c" | "cpp" | "arduino" | "java" | "csharp") && s.trim_end().ends_with('{') && !s.starts_with([' ', '\t', '}']) {
        return spans.iter().find(|x| x.2 == Tok::Func).map(|x| s[x.0..x.1].to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn toks(file: &str, src: &str) -> Vec<(String, Tok)> {
        let l = for_file(Some(Path::new(file)), "");
        let mut st = 0;
        let mut out = vec![];
        for s in src.lines() {
            let (sp, e) = line(&l, s, st);
            let mut last = 0;
            for (a, b, t) in sp {
                assert!(a >= last && b >= a, "{file}: tramos en desorden en {s:?}");
                last = b;
                out.push((s[a..b].to_string(), t));
            }
            st = e;
        }
        out
    }
    fn has(v: &[(String, Tok)], s: &str, t: Tok) {
        assert!(v.iter().any(|x| x.0 == s && x.1 == t), "falta {s:?} {t:?} en {v:?}");
    }
    #[test]
    fn rust_y_comentarios_de_varias_lineas() {
        let v = toks("a.rs", "fn a<'x>(c: char) { 'y'; vec![0..10] } /* uno\ndos */ let");
        has(&v, "fn", Tok::Kw);
        has(&v, "vec", Tok::Func);
        has(&v, "'x", Tok::Attr);
        has(&v, "'y'", Tok::Str);
        has(&v, "0", Tok::Num);
        has(&v, "dos */", Tok::Com);
        has(&v, "let", Tok::Kw);
    }
    #[test]
    fn html_con_script_y_estilo() {
        let v = toks("a.html", "<p class=\"x\">hola</p><script>\nconst a = 1;\n</script>\n<style>\n.b { color: red; }\n</style>");
        has(&v, "class", Tok::Attr);
        has(&v, "const", Tok::Kw);
        has(&v, "color", Tok::Attr);
        has(&v, "</style", Tok::Tag);
    }
    #[test]
    fn otros_formatos() {
        has(&toks("a.json", "{\"k\": \"v\", \"n\": 1}"), "\"k\"", Tok::Attr);
        has(&toks("a.md", "# T\n```python\ndef x():\n```\nfin `c`"), "def", Tok::Kw);
        has(&toks("a.yml", "a: b # c"), "# c", Tok::Com);
        has(&toks("a.py", "x = \"\"\"uno\ndos\"\"\"\nif x: pass"), "if", Tok::Kw);
        has(&toks("bomba.st", "IF nivel THEN"), "IF", Tok::Kw);
        assert_eq!(for_file(Some(Path::new("Dockerfile")), "").id, "dockerfile");
        assert_eq!(for_file(None, "#!/usr/bin/env python3").id, "python");
    }
    #[test]
    fn nunca_falla_con_texto_raro() {
        let bits = ["\"", "'", "`", "/*", "*/", "ñ", "🎉", "<!--", "<script>", "```rust", "\\", "#", "$", "{", "}", "${", ":", "=", "[", "](", "a", " ", "0..", "@", "&", "--[[", "\u{301}"];
        let mut x: u32 = 7;
        for s in SPECS {
            let ext = s.files.split(' ').next().unwrap();
            for _ in 0..300 {
                let mut t = String::new();
                for _ in 0..14 {
                    x = x.wrapping_mul(1103515245).wrapping_add(12345);
                    t.push_str(bits[(x >> 16) as usize % bits.len()]);
                    if x >> 28 == 3 { t.push('\n'); }
                }
                toks(&format!("a.{ext}"), &t);
            }
        }
    }
}
