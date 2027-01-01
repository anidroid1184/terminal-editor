//! Tienda de extensiones: busca e instala desde Open VSX, el registro abierto
//! con el mismo formato de VS Code. La red la pone `curl`, que ya viene con
//! Linux, macOS y Windows: así el editor no carga con un cliente HTTP.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tx::ext::{Ext, Src};
use tx::host::StoreItem;

fn base() -> String {
    std::env::var("TX_TIENDA").unwrap_or_else(|_| "https://open-vsx.org".into()).trim_end_matches('/').into()
}
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn get(url: &str, max_mb: u32) -> Result<Vec<u8>, String> {
    let local = url.starts_with("http://localhost:") || url.starts_with("http://127.0.0.1:");
    if !url.starts_with("https://") && !local {
        return Err("la tienda respondió con una dirección que no es segura".into());
    }
    let max = (max_mb as u64 * 1_048_576).to_string();
    let mut c = Command::new("curl");
    c.args(["-q", "-fsSL", "--connect-timeout", "10", "--max-time", "120", "--max-redirs", "5", "--max-filesize", &max, "-A", concat!("tx/", env!("CARGO_PKG_VERSION"))]);
    if !local {
        c.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    let o = c.arg("--").arg(url).stdin(Stdio::null()).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { "falta instalar curl (sudo apt install curl)".into() } else { e.to_string() }
    })?;
    if o.status.success() {
        return Ok(o.stdout);
    }
    Err(match o.status.code() {
        Some(6 | 7 | 28) => "sin conexión con open-vsx.org".into(),
        Some(22) => format!("la tienda respondió con un error: {}", String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("curl: ")),
        Some(63) => format!("pesa más de {max_mb} MB"),
        _ => String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("curl: ").to_string(),
    })
}
fn json(url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get(url, 20)?).map_err(|_| "la tienda respondió algo que no entiendo".into())
}
fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}
pub fn search(q: &str) -> Result<Vec<StoreItem>, String> {
    // Sin texto se muestran los temas más descargados: lo que siempre sirve.
    let url = if q.trim().is_empty() {
        format!("{}/api/-/search?category=Themes&sortBy=downloadCount&sortOrder=desc&size=40", base())
    } else {
        format!("{}/api/-/search?query={}&size=40", base(), enc(q.trim()))
    };
    let v = json(&url)?;
    let s = |v: &Value| plain(v.as_str().unwrap_or(""));
    Ok(v["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| StoreItem {
            id: format!("{}.{}", s(&x["namespace"]), s(&x["name"])),
            title: if x["displayName"].as_str().unwrap_or("").is_empty() { s(&x["name"]) } else { s(&x["displayName"]) },
            desc: s(&x["description"]),
            version: s(&x["version"]),
            downloads: x["downloadCount"].as_u64().unwrap_or(0),
        })
        .collect())
}
fn valid(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}
/// Descarga, comprueba e instala. Devuelve el nombre de la carpeta y un resumen.
pub fn install(id: &str, dir: &Path) -> Result<(String, String), String> {
    fetch(id, dir, 0)
}
fn fetch(id: &str, dir: &Path, depth: u8) -> Result<(String, String), String> {
    if id.to_lowercase().ends_with(".vsix") {
        let b = std::fs::read(id).map_err(|e| e.to_string())?;
        return unpack(&b, dir);
    }
    let (ns, name) = id.split_once('.').filter(|(a, b)| valid(a) && valid(b)).ok_or("se escribe como autor.nombre")?;
    let v = json(&format!("{}/api/{ns}/{name}", base()))?;
    // Las que traen un programa compilado publican una descarga por sistema.
    let (url, sum) = pick(&v, platform()).ok_or("esa extensión no tiene versión para este sistema")?;
    let b = get(&url, 200)?;
    if let Some(u) = &sum {
        let want = String::from_utf8_lossy(&get(u, 1)?).split_whitespace().next().unwrap_or("").to_lowercase();
        let got: String = Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
        if want != got {
            return Err("la descarga llegó dañada (no coincide su firma SHA-256)".into());
        }
    }
    let (id, mut note) = unpack(&b, dir)?;
    // Algunas no sirven sin otra. Una sola ronda: las dependencias no suelen tener más.
    let pkg = std::fs::read_to_string(dir.join(&id).join("package.json")).ok().and_then(|s| tx::theme::jsonc(&s)).unwrap_or(Value::Null);
    for need in pkg["extensionDependencies"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
        let low = need.to_lowercase();
        if depth == 0 && !low.starts_with("vscode.") && !dir.join(&low).exists() {
            match fetch(need, dir, 1) {
                Ok(_) => note += &format!(", con {need}"),
                Err(e) => note += &format!("; falta {need}: {e}"),
            }
        }
    }
    Ok((id, note))
}
/// Nombre de este sistema en la tienda.
fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        _ if Path::new("/etc/alpine-release").exists() => "alpine",
        o => o,
    };
    let cpu = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "arm" => "armhf",
        a => a,
    };
    format!("{os}-{cpu}")
}
/// Descarga y firma para este sistema, o las que sirven en cualquiera.
fn pick(v: &Value, me: String) -> Option<(String, Option<String>)> {
    let (ds, f) = (&v["downloads"], &v["files"]);
    let main = f["download"].as_str();
    let url = ds[&me].as_str().or(ds["universal"].as_str()).or(main.filter(|_| ds.as_object().map(|o| o.is_empty()).unwrap_or(true)))?;
    // La firma que viene en la ficha es la de su descarga principal; las demás siguen el mismo nombre.
    let sum = f["sha256"].as_str().and_then(|s| if Some(url) == main { Some(s.to_string()) } else { url.strip_suffix(".vsix").map(|u| format!("{u}.sha256")) });
    Some((url.into(), sum))
}
fn unpack(b: &[u8], dir: &Path) -> Result<(String, String), String> {
    let files = entries(b).ok_or("el archivo .vsix está dañado")?;
    let pkg = files.iter().find(|f| f.name == "extension/package.json").ok_or("no parece una extensión de VS Code")?;
    let pkg = String::from_utf8(inflate(b, pkg)?).map_err(|_| "su package.json no es texto")?;
    let v = tx::theme::jsonc(&pkg).ok_or("su package.json no se entiende")?;
    let (Some(ns), Some(name)) = (v["publisher"].as_str(), v["name"].as_str()) else { return Err("le falta autor o nombre".into()) };
    let id = format!("{ns}.{name}").to_lowercase();
    if !valid(&id) {
        return Err("tiene un nombre que no se puede usar de carpeta".into());
    }
    let x = Ext::parse(&pkg, Src::Dir(PathBuf::new())).ok_or("su package.json no se entiende")?;
    // Una extensión sin nada aprovechable solo confundiría: mejor decirlo.
    if !x.useful() {
        return Err(if v["browser"].is_string() {
            format!("{} solo funciona en un navegador", x.title)
        } else {
            format!("{} no trae nada que se pueda usar en la terminal", x.title)
        });
    }
    let tmp = dir.join(format!(".{id}.nueva"));
    let _ = std::fs::remove_dir_all(&tmp);
    let go = || -> Result<(), String> {
        let mut total = 0usize;
        for f in &files {
            let Some(rel) = f.name.strip_prefix("extension/").filter(|r| !r.is_empty() && !r.ends_with('/')) else { continue };
            // Sin programa basta con los archivos de configuración; con programa hace falta casi todo.
            let low = rel.to_lowercase();
            if x.js {
                if low.ends_with(".map") {
                    continue;
                }
            } else if !(low.ends_with(".json") || low.ends_with(".jsonc") || low.ends_with(".tmlanguage") || low.ends_with(".tmtheme") || low.ends_with(".code-snippets") || low.starts_with("license")) || low.starts_with("node_modules/") {
                continue;
            }
            if rel.split(['/', '\\']).any(|p| p == ".." || p.contains(':')) || rel.starts_with(['/', '\\']) {
                return Err("trae rutas peligrosas".into());
            }
            total += f.size;
            if total > 800 << 20 {
                return Err("es demasiado grande".into());
            }
            let p = tmp.join(rel);
            let data = inflate(b, f).unwrap_or_default();
            std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&p, &data)).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            if x.js && (f.run || data.starts_with(b"\x7fELF") || data.starts_with(b"#!")) {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
        let to = dir.join(&id);
        if to.exists() {
            std::fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &to).map_err(|e| e.to_string())
    };
    if let Err(e) = go() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok((id, format!("{}: {}", x.title, x.summary())))
}

struct Entry {
    name: String,
    method: u16,
    packed: usize,
    size: usize,
    at: usize,
    /// Marcado como ejecutable al empaquetar.
    run: bool,
}
fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}
/// Índice de un .zip, leído desde el directorio que lleva al final.
fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    let from = b.len().saturating_sub(66_000);
    let end = (from..b.len().saturating_sub(21)).rev().find(|i| b[*i..].starts_with(b"PK\x05\x06"))?;
    let (n, mut i) = (u16_at(b, end + 10)?, u32_at(b, end + 16)?);
    let mut out = vec![];
    for _ in 0..n {
        if !b.get(i..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let (nl, xl, cl) = (u16_at(b, i + 28)?, u16_at(b, i + 30)?, u16_at(b, i + 32)?);
        let name = String::from_utf8_lossy(b.get(i + 46..i + 46 + nl)?).to_string();
        out.push(Entry { name, method: u16_at(b, i + 10)? as u16, packed: u32_at(b, i + 20)?, size: u32_at(b, i + 24)?, at: u32_at(b, i + 42)?, run: u32_at(b, i + 38)? >> 16 & 0o111 != 0 });
        i += 46 + nl + xl + cl;
    }
    Some(out)
}
fn inflate(b: &[u8], e: &Entry) -> Result<Vec<u8>, String> {
    let bad = || format!("no pude descomprimir {}", e.name);
    let data = (|| {
        let a = e.at + 30 + u16_at(b, e.at + 26)? + u16_at(b, e.at + 28)?;
        b.get(a..a.checked_add(e.packed)?)
    })()
    .ok_or_else(bad)?;
    match e.method {
        0 => Ok(data.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, e.size.min(256 << 20)).map_err(|_| bad()),
        _ => Err(bad()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descarga_de_cada_sistema() {
        let v = serde_json::json!({ "files": { "download": "https://x/r@alpine-arm64.vsix", "sha256": "https://x/r@alpine-arm64.sha256" }, "downloads": { "linux-x64": "https://x/r@linux-x64.vsix", "alpine-arm64": "https://x/r@alpine-arm64.vsix" } });
        assert_eq!(pick(&v, "linux-x64".into()), Some(("https://x/r@linux-x64.vsix".into(), Some("https://x/r@linux-x64.sha256".into()))));
        assert_eq!(pick(&v, "win32-x64".into()), None);
        let v = serde_json::json!({ "files": { "download": "https://x/p.vsix", "sha256": "https://x/p.sha256" }, "downloads": { "universal": "https://x/p.vsix" } });
        assert_eq!(pick(&v, "darwin-arm64".into()), Some(("https://x/p.vsix".into(), Some("https://x/p.sha256".into()))));
    }
}
