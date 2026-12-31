//! Icono y color de cada tipo de archivo. Con Nerd Font se ve el logo;
//! sin ella, una insignia de dos letras del mismo color.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Icon {
    pub glyph: char,
    pub badge: &'static str,
    pub color: u32,
}
const fn i(glyph: u32, badge: &'static str, color: u32) -> Icon {
    Icon { glyph: match char::from_u32(glyph) { Some(c) => c, None => ' ' }, badge, color }
}
pub const FOLDER: char = '\u{f07b}';
pub const FOLDER_OPEN: char = '\u{f07c}';

pub fn file(name: &str) -> Icon {
    let low = name.to_lowercase();
    match low.as_str() {
        "dockerfile" | "containerfile" | "docker-compose.yml" | "compose.yml" | ".dockerignore" => return i(0xf308, "dk", 0x2496ed),
        "makefile" | "cmakelists.txt" => return i(0xe673, "mk", 0xc98a5a),
        "package.json" | "package-lock.json" | ".npmrc" => return i(0xe71e, "np", 0xe0524d),
        "license" | "license.txt" | "license.md" => return i(0xf084, "©", 0xd9b44a),
        ".gitignore" | ".gitattributes" | ".gitconfig" | ".gitmodules" => return i(0xe702, "gi", 0xf0644a),
        _ if low.starts_with(".env") => return i(0xf013, "ev", 0xe0c95a),
        _ => {}
    }
    let ext = low.rsplit_once('.').map(|x| x.1).unwrap_or("");
    match ext {
        "rs" => i(0xe7a8, "rs", 0xe58a5c),
        "js" | "mjs" | "cjs" => i(0xe781, "js", 0xf0d44c),
        "jsx" | "tsx" => i(0xe7ba, "⚛ ", 0x5ccfe6),
        "ts" | "mts" => i(0xe628, "ts", 0x4a9ae8),
        "py" | "pyw" | "pyi" => i(0xe73c, "py", 0x62a9e8),
        "go" => i(0xe627, "go", 0x4fc3dd),
        "c" => i(0xe61e, "c ", 0x6aa5e0),
        "h" | "hpp" | "hh" => i(0xe61e, "h ", 0xb08be0),
        "cpp" | "cc" | "cxx" => i(0xe61d, "c+", 0x6aa5e0),
        "ino" | "pde" => i(0xf34b, "∞ ", 0x36b8bd),
        "st" | "scl" => i(0xf2db, "st", 0x6fd08c),
        "java" | "jar" => i(0xe738, "ja", 0xe8875a),
        "kt" | "kts" => i(0xe634, "kt", 0xb68cf5),
        "cs" => i(0xf031b, "c#", 0x8fcf6a),
        "php" => i(0xe73d, "ph", 0x9aa3e0),
        "rb" => i(0xe739, "rb", 0xe0605a),
        "lua" => i(0xe620, "lu", 0x6f9df0),
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" => i(0xe795, "$ ", 0x8fd06a),
        "sql" | "db" | "sqlite" => i(0xf1c0, "db", 0xe0a45a),
        "html" | "htm" => i(0xe736, "<>", 0xf07a4a),
        "vue" => i(0xe6a0, "vu", 0x5fcf95),
        "svelte" => i(0xe697, "sv", 0xff6a3d),
        "css" => i(0xe749, "# ", 0x5a9ff0),
        "scss" | "sass" | "less" => i(0xe74b, "# ", 0xe07aa8),
        "json" | "jsonc" | "webmanifest" => i(0xe60b, "{}", 0xe6cf5a),
        "toml" => i(0xe6b2, "tm", 0xcf8a6a),
        "yml" | "yaml" => i(0xe6a8, "ym", 0xe0707a),
        "ini" | "cfg" | "conf" | "properties" => i(0xe615, "cf", 0x9aa8b5),
        "xml" | "svg" => i(0xf1c5, "sv", 0xe8a65a),
        "md" | "markdown" | "mdx" => i(0xe73e, "md", 0x8fb8e0),
        "txt" | "log" => i(0xf15c, "tx", 0x9aa8b5),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp" => i(0xf1c5, "im", 0xb58ce8),
        "pdf" => i(0xf1c1, "pd", 0xe8605a),
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" | "zst" => i(0xf1c6, "zp", 0xd0a95a),
        "lock" => i(0xf023, "lk", 0x8a97a5),
        "mp4" | "mkv" | "webm" | "mov" => i(0xf008, "vi", 0xe08ab0),
        "mp3" | "wav" | "ogg" | "flac" => i(0xf001, "au", 0x6fd0b0),
        "ttf" | "otf" | "woff" | "woff2" => i(0xf031, "Aa", 0xb0bac5),
        "swift" => i(0xe755, "sw", 0xf0744a),
        "dart" => i(0xe798, "da", 0x4fb8e0),
        "zig" => i(0xe6a9, "zg", 0xf0a840),
        "rhai" => i(0xf12e, "rh", 0xe8b45a),
        _ => i(0xf15b, "· ", 0x8a97a5),
    }
}
