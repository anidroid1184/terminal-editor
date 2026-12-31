//! Uso semanal de las herramientas de IA: Claude Code, Codex, Gemini CLI y Cursor.
//! Todo sale de archivos que ya están en el equipo; nada se envía a ninguna parte.
use serde_json::Value;
use std::collections::HashMap;

/// Un límite del plan, tal como lo informa la propia herramienta.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub label: String,
    pub pct: f64,
    pub reset: i64,
}
#[derive(Clone, Debug)]
struct Row {
    ts: i64,
    fresh: u64,
    cache: u64,
    model: String,
}
#[derive(Clone, Debug, Default)]
pub struct Tool {
    pub name: &'static str,
    /// Se encontraron archivos de la herramienta en este equipo.
    pub found: bool,
    pub limits: Vec<Limit>,
    /// Cuándo se vieron los límites, en segundos.
    pub seen: i64,
    pub notes: Vec<String>,
    rows: HashMap<String, Row>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Text,
    Dim,
    Accent,
    Warn,
    Bad,
    Title,
}
pub type Line = Vec<(String, Tone)>;

pub const TOOLS: [&str; 4] = ["Claude Code", "Codex", "Gemini CLI", "Cursor"];

fn num(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}
/// "2026-01-31T09:08:07.123Z" a segundos desde 1970.
pub fn epoch(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + n(11, 13).unwrap_or(0) * 3600 + n(14, 16).unwrap_or(0) * 60 + n(17, 19).unwrap_or(0))
}

impl Tool {
    pub fn new(name: &'static str) -> Tool {
        Tool { name, ..Tool::default() }
    }
    /// Una misma respuesta puede estar escrita varias veces: queda la más completa.
    fn add(&mut self, key: String, r: Row) {
        match self.rows.get(&key) {
            Some(o) if o.fresh + o.cache >= r.fresh + r.cache => {}
            _ => {
                self.rows.insert(key, r);
            }
        }
    }
    /// Una conversación de Claude Code (`~/.claude/projects/**/*.jsonl`).
    pub fn claude(&mut self, text: &str) {
        for l in text.lines().filter(|l| l.contains("\"usage\"")) {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            let (m, u) = (&v["message"], &v["message"]["usage"]);
            let model = m["model"].as_str().unwrap_or("");
            let (Some(ts), Some(id), true) = (v["timestamp"].as_str().and_then(epoch), m["id"].as_str(), u.is_object()) else { continue };
            if model.starts_with('<') {
                continue;
            }
            self.add(
                format!("{id} {}", v["requestId"].as_str().unwrap_or("")),
                Row {
                    ts,
                    fresh: num(u, "input_tokens") + num(u, "output_tokens") + num(u, "cache_creation_input_tokens"),
                    cache: num(u, "cache_read_input_tokens"),
                    model: model.trim_start_matches("claude-").into(),
                },
            );
        }
    }
    /// Lo que guardó `tx uso claude` de la barra de estado de Claude Code.
    pub fn claude_limits(&mut self, text: &str) {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return };
        self.seen = v["at"].as_i64().unwrap_or(0);
        self.limits.clear();
        for (k, label) in [("seven_day", "Semana"), ("five_hour", "5 horas")] {
            if let Some(pct) = v[k]["used_percentage"].as_f64() {
                self.limits.push(Limit { label: label.into(), pct, reset: v[k]["resets_at"].as_i64().unwrap_or(0) });
            }
        }
    }
    /// Una sesión de Codex (`~/.codex/sessions/**/rollout-*.jsonl`).
    pub fn codex(&mut self, text: &str) {
        let mut model = String::new();
        let mut last = 0;
        for l in text.lines().filter(|l| l.contains("\"token_count\"") || l.contains("\"turn_context\"")) {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            let p = &v["payload"];
            if v["type"] == "turn_context" {
                model = p["model"].as_str().unwrap_or("").into();
                continue;
            }
            let Some(ts) = v["timestamp"].as_str().and_then(epoch) else { continue };
            if p["type"] != "token_count" {
                continue;
            }
            let (u, total) = (&p["info"]["last_token_usage"], num(&p["info"]["total_token_usage"], "total_tokens"));
            // El mismo conteo se repite cuando solo cambian los límites.
            if u.is_object() && total != last {
                last = total;
                let cache = num(u, "cached_input_tokens");
                let fresh = num(u, "input_tokens").saturating_sub(cache) + num(u, "output_tokens");
                self.add(format!("{ts} {total}"), Row { ts, fresh, cache, model: model.clone() });
            }
            let r = &p["rate_limits"];
            if ts >= self.seen && matches!(r["limit_id"].as_str(), None | Some("codex")) {
                let mut v: Vec<(i64, Limit)> = vec![];
                for w in [&r["primary"], &r["secondary"]] {
                    if let Some(pct) = w["used_percent"].as_f64() {
                        let min = w["window_minutes"].as_i64().unwrap_or(0);
                        let label = match min {
                            0 => "Plan".into(),
                            10_080 => "Semana".into(),
                            m if m % 1440 == 0 => format!("{} días", m / 1440),
                            m => format!("{} horas", (m + 30) / 60),
                        };
                        v.push((min, Limit { label, pct, reset: w["resets_at"].as_i64().unwrap_or(0) }));
                    }
                }
                if !v.is_empty() {
                    v.sort_by_key(|x| -x.0);
                    self.limits = v.into_iter().map(|x| x.1).collect();
                    self.seen = ts;
                }
            }
        }
    }
    /// Una conversación de Gemini CLI: un solo JSON o uno por línea, según la versión.
    pub fn gemini(&mut self, text: &str) {
        match serde_json::from_str::<Value>(text) {
            Ok(v) => self.gemini_walk(&v),
            Err(_) => text.lines().filter(|l| l.contains("\"tokens\"")).filter_map(|l| serde_json::from_str(l).ok()).for_each(|v| self.gemini_walk(&v)),
        }
    }
    fn gemini_walk(&mut self, v: &Value) {
        let t = &v["tokens"];
        if let (true, Some(id), Some(ts)) = (t.is_object(), v["id"].as_str(), v["timestamp"].as_str().and_then(epoch)) {
            let cache = num(t, "cached");
            let fresh = num(t, "input").saturating_sub(cache) + num(t, "output") + num(t, "thoughts");
            return self.add(id.into(), Row { ts, fresh, cache, model: v["model"].as_str().unwrap_or("").trim_start_matches("gemini-").into() });
        }
        match v {
            Value::Array(a) => a.iter().for_each(|x| self.gemini_walk(x)),
            Value::Object(o) => o.values().filter(|x| x.is_array() || x.is_object()).for_each(|x| self.gemini_walk(x)),
            _ => {}
        }
    }
    /// El CSV que exporta el panel web de Cursor. Las columnas cambian de lugar entre versiones.
    pub fn cursor(&mut self, text: &str) {
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        let head = csv(lines.next().unwrap_or(""));
        let col = |s: &str| head.iter().position(|h| h == s);
        let (Some(date), Some(model), Some(out)) = (col("Date"), col("Model"), col("Output Tokens")) else {
            self.notes.push("El CSV de Cursor no trae las columnas esperadas".into());
            return;
        };
        let (a, b, c) = (col("Input (w/ Cache Write)"), col("Input (w/o Cache Write)"), col("Cache Read"));
        for (i, l) in lines.enumerate() {
            let f = csv(l);
            let n = |i: Option<usize>| i.and_then(|i| f.get(i)).map(|s| s.replace(',', "")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let Some(ts) = f.get(date).and_then(|s| epoch(s)) else { continue };
            self.add(i.to_string(), Row { ts, fresh: n(a) + n(b) + n(Some(out)), cache: n(c), model: f.get(model).cloned().unwrap_or_default() });
        }
    }
    /// Tokens nuevos y leídos de caché por día; el último es hoy.
    pub fn week(&self, now: i64, zone: i64) -> ([u64; 7], u64, Vec<(String, u64)>) {
        let today = (now + zone).div_euclid(86_400);
        let (mut days, mut cache, mut by) = ([0; 7], 0, HashMap::<&str, u64>::new());
        for r in self.rows.values() {
            let ago = today - (r.ts + zone).div_euclid(86_400);
            if (0..7).contains(&ago) {
                days[6 - ago as usize] += r.fresh;
                cache += r.cache;
                *by.entry(&r.model).or_default() += r.fresh;
            }
        }
        let mut by: Vec<_> = by.into_iter().filter(|x| x.1 > 0 && !x.0.is_empty()).map(|x| (x.0.to_string(), x.1)).collect();
        by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        (days, cache, by)
    }
}
fn csv(l: &str) -> Vec<String> {
    let (mut out, mut cur, mut q) = (vec![], String::new(), false);
    for c in l.trim_end_matches('\r').chars() {
        match c {
            '"' => q = !q,
            ',' if !q => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}
/// 1234567 como "1,2 M".
pub fn short(n: u64) -> String {
    let f = |d: u64, s: &str| {
        let t = n / (d / 10);
        if t >= 100 || t % 10 == 0 { format!("{} {s}", t / 10) } else { format!("{},{} {s}", t / 10, t % 10) }
    };
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => f(1000, "mil"),
        _ => f(1_000_000, "M"),
    }
}
/// Un rato en palabras: "2 h 10 min", "3 días 4 h".
pub fn span(s: i64) -> String {
    let m = (s.max(0) + 59) / 60;
    match m {
        0..=59 => format!("{m} min"),
        60..=1439 if m % 60 == 0 => format!("{} h", m / 60),
        60..=1439 => format!("{} h {} min", m / 60, m % 60),
        _ => {
            let (d, h) = (m / 1440, m % 1440 / 60);
            let d = format!("{d} {}", if d == 1 { "día" } else { "días" });
            if h == 0 { d } else { format!("{d} {h} h") }
        }
    }
}
fn pad(s: &str, w: usize) -> String {
    format!("{s}{}", " ".repeat(w.saturating_sub(s.chars().count())))
}
/// El informe completo, para la ventana del editor y para `tx uso`.
pub fn report(tools: &[Tool], now: i64, zone: i64, width: usize) -> Vec<Line> {
    use Tone::*;
    // Columnas más angostas en ventanas pequeñas.
    let (col, size) = ((width.saturating_sub(2) / 7).clamp(5, 10), if width < 64 { 10 } else { 24 });
    let mut out: Vec<Line> = vec![];
    let line = |s: &str, t: Tone| vec![(s.to_string(), t)];
    for x in tools {
        let (days, cache, models) = x.week(now, zone);
        let sum: u64 = days.iter().sum();
        if !x.found {
            out.push(vec![(pad(x.name, 13), Title), ("sin datos en este equipo".into(), Dim)]);
        } else {
            let mut l = vec![(pad(x.name, 13), Title), (short(sum), Text), (" tokens en 7 días".into(), Dim)];
            if cache > 0 {
                l.push((format!(", más {} de caché", short(cache)), Dim));
            }
            out.push(l);
        }
        for m in &x.limits {
            // Pasada la hora de reinicio, el porcentaje guardado ya no vale.
            let old = m.reset > 0 && m.reset <= now;
            let pct = if old { 0.0 } else { m.pct };
            let n = ((pct / 100.0 * size as f64).round() as usize).clamp((pct > 0.0) as usize, size);
            let tone = if pct >= 90.0 { Bad } else if pct >= 70.0 { Warn } else { Accent };
            let when = if old { "ya se reinició".into() } else if m.reset > 0 { format!("se reinicia en {}", span(m.reset - now)) } else { String::new() };
            out.push(vec![(format!("  {}", pad(&m.label, 9)), Text), ("━".repeat(n), tone), ("─".repeat(size - n), Dim), (format!(" {:>3} %  ", pct.round()), Text), (when, Dim)]);
        }
        if !x.limits.is_empty() && now - x.seen > 600 {
            out.push(line(&format!("  Porcentajes vistos hace {}", span(now - x.seen)), Dim));
        }
        if sum > 0 {
            if !x.limits.is_empty() {
                out.push(vec![]);
            }
            let top = *days.iter().max().unwrap_or(&1);
            let (mut a, mut b, mut c) = (vec![("  ".to_string(), Text)], "  ".to_string(), "  ".to_string());
            let today = (now + zone).div_euclid(86_400);
            for (i, n) in days.iter().enumerate() {
                let k = if *n == 0 { 0 } else { (n * 8).div_ceil(top).clamp(1, 8) as usize };
                let bar: String = std::iter::repeat_n([' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][k], col / 2).collect();
                a.push((pad(&bar, col), Accent));
                let wd = (today - 6 + i as i64 + 4).rem_euclid(7) as usize;
                b += &pad(if i == 6 { "hoy" } else { ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"][wd] }, col);
                c += &pad(&short(*n).replace(" mil", if col < 8 { "k" } else { " mil" }), col);
            }
            out.push(a);
            out.push(line(b.trim_end(), Dim));
            out.push(line(c.trim_end(), Text));
            if !models.is_empty() {
                let s: Vec<String> = models.iter().take(3).map(|m| format!("{} {}", m.0, short(m.1))).collect();
                out.push(line(&format!("  {}", s.join(" · ")), Dim));
            }
        }
        for n in &x.notes {
            out.push(line(&format!("  {n}"), Dim));
        }
        out.push(vec![]);
    }
    out.push(line("Los tokens son los de este equipo. Los porcentajes son de tu cuenta.", Dim));
    out
}
/// Lo que Claude Code entrega a su barra de estado: qué guardar y qué mostrar ahí.
pub fn status(text: &str, now: i64) -> (Option<String>, String) {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let mut show = v["model"]["display_name"].as_str().unwrap_or("Claude").to_string();
    let r = &v["rate_limits"];
    let mut save = serde_json::json!({ "at": now });
    for (k, label) in [("five_hour", "5 h"), ("seven_day", "semana")] {
        if let Some(p) = r[k]["used_percentage"].as_f64() {
            show += &format!(" · {label} {} %", p.round());
            save[k] = r[k].clone();
        }
    }
    (r.is_object().then(|| save.to_string()), show)
}
/// Agrega la barra de estado a los ajustes de Claude Code sin tocar nada más del archivo.
pub fn connect(settings: &str, exe: &str) -> Result<String, String> {
    let empty = settings.trim().is_empty();
    let v: Value = if empty { serde_json::json!({}) } else { serde_json::from_str(settings).map_err(|_| "los ajustes de Claude Code tienen un error de formato")? };
    let o = v.as_object().ok_or("los ajustes de Claude Code tienen un error de formato")?;
    if let Some(s) = o.get("statusLine") {
        let ours = s["command"].as_str().is_some_and(|c| c.ends_with(" uso claude"));
        return Err(if ours { "ya está conectado".into() } else { "ya tienes otra barra de estado en Claude Code y no la voy a reemplazar".into() });
    }
    let cmd = format!("'{}' uso claude", exe.replace('\'', "'\\''"));
    let add = format!("\n  \"statusLine\": {}", serde_json::json!({ "type": "command", "command": cmd }));
    if empty || o.is_empty() {
        return Ok(format!("{{{add}\n}}\n"));
    }
    let i = settings.find('{').unwrap_or(0) + 1;
    Ok(format!("{}{add},{}", &settings[..i], &settings[i..]))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    const NOW: i64 = 1_798_750_800; // 2026-12-31 21:00 UTC, jueves

    #[test]
    fn fechas_y_numeros() {
        assert_eq!(epoch("2026-12-31T21:00:00.000Z"), Some(NOW));
        assert_eq!(epoch("2024-02-29"), Some(1_709_164_800));
        assert_eq!([short(999), short(1000), short(45_600), short(1_250_000), short(999_999)], ["999", "1 mil", "45 mil", "1,2 M", "999 mil"].map(String::from));
        assert_eq!([span(7800), span(86_400), span(273_600), span(20)], ["2 h 10 min", "1 día", "3 días 4 h", "1 min"].map(String::from));
    }
    #[test]
    fn claude_no_cuenta_doble() {
        let mut t = Tool::new("Claude Code");
        let l = |id: &str, out: u64, day: &str| format!(r#"{{"type":"assistant","timestamp":"2026-12-{day}T10:00:00.000Z","requestId":"r","message":{{"id":"{id}","model":"claude-opus-5-6","usage":{{"input_tokens":10,"output_tokens":{out},"cache_creation_input_tokens":100,"cache_read_input_tokens":5000}}}}}}"#);
        t.claude(&[l("a", 1, "31"), l("a", 90, "31"), l("b", 90, "25"), l("c", 90, "24"), "basura \"usage\"".into()].join("\n"));
        let (d, cache, m) = t.week(NOW, 0);
        assert_eq!((d[6], d[0], d.iter().sum::<u64>(), cache), (200, 200, 400, 10_000));
        assert_eq!(m, [("opus-5-6".to_string(), 400)]);
        // A las 21:00 UTC en Colombia sigue siendo el mismo día; en Tokio ya es mañana.
        assert_eq!(t.week(NOW, 9 * 3600).0[5], 200);
    }
    #[test]
    fn codex_limites_y_repetidos() {
        let mut t = Tool::new("Codex");
        let c = |h: u32, total: u64, pct: u32| format!(r#"{{"timestamp":"2026-12-31T{h}:00:00Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"total_tokens":{total}}},"last_token_usage":{{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50}}}},"rate_limits":{{"limit_id":"codex","primary":{{"used_percent":{pct}.0,"window_minutes":300,"resets_at":1798754400}},"secondary":{{"used_percent":91.4,"window_minutes":10080,"resets_at":1798700000}}}}}}}}"#);
        t.codex(&[r#"{"timestamp":"2026-12-31T10:00:00Z","type":"turn_context","payload":{"model":"gpt-x"}}"#.into(), c(11, 1050, 5), c(12, 1050, 7), c(13, 2100, 9)].join("\n"));
        let (d, cache, m) = t.week(NOW, 0);
        assert_eq!((d[6], cache, m[0].0.as_str()), (500, 1600, "gpt-x"));
        assert_eq!(t.limits.iter().map(|l| (l.label.as_str(), l.pct)).collect::<Vec<_>>(), [("Semana", 91.4), ("5 horas", 9.0)]);
        t.found = true;
        let s: Vec<String> = report(&[t], NOW, 0, 72).iter().map(|l| l.iter().map(|x| x.0.as_str()).collect()).collect();
        assert!(s[1].contains("  0 %  ya se reinició") && s[2].contains("  9 %  se reinicia en 1 h"), "{s:#?}");
    }
    #[test]
    fn gemini_y_cursor() {
        let m = r#"{"id":"1","timestamp":"2026-12-31T01:00:00Z","type":"gemini","model":"gemini-3-pro","tokens":{"input":100,"output":5,"cached":60,"thoughts":3,"total":108}}"#;
        for s in [format!(r#"{{"messages":[{m}]}}"#), format!("{{\"sessionId\":\"x\"}}\n{m}\n{m}")] {
            let mut t = Tool::new("Gemini CLI");
            t.gemini(&s);
            assert_eq!((t.week(NOW, 0).0[6], t.week(NOW, 0).1), (48, 60));
        }
        let mut t = Tool::new("Cursor");
        t.cursor("\u{feff}Date,Kind,Model,Max Mode,Input (w/ Cache Write),Input (w/o Cache Write),Cache Read,Output Tokens,Total Tokens,Cost\r\n\"2026-12-30T05:00:00.000Z\",\"Included\",\"auto, x\",\"No\",\"10\",\"1,020\",\"7\",\"30\",\"1067\",\"0.1\"\r\n");
        assert_eq!((t.week(NOW, 0).0[5], t.week(NOW, 0).2[0].0.as_str()), (1060, "auto, x"));
    }
    #[test]
    fn conectar_respeta_los_ajustes() {
        let s = "{\n  // no\n}";
        assert!(connect(s, "tx").is_err());
        let r = connect("{\n  \"model\": \"opus\"\n}\n", "/home/ana maría/tx").unwrap();
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!((v["model"].as_str(), v["statusLine"]["command"].as_str()), (Some("opus"), Some("'/home/ana maría/tx' uso claude")));
        assert!(r.ends_with("\n  \"model\": \"opus\"\n}\n"));
        assert_eq!(connect(&r, "tx").unwrap_err(), "ya está conectado");
        assert!(serde_json::from_str::<Value>(&connect("", "tx").unwrap()).is_ok() && serde_json::from_str::<Value>(&connect("{ }", "tx").unwrap()).is_ok());
        assert!(connect(r#"{"statusLine":{"command":"mia"}}"#, "tx").is_err());
        let (save, show) = status(r#"{"model":{"display_name":"Opus"},"rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":5},"seven_day":{"used_percentage":41.2,"resets_at":9}}}"#, 7);
        assert_eq!(show, "Opus · 5 h 24 % · semana 41 %");
        let mut t = Tool::new("Claude Code");
        t.claude_limits(&save.unwrap());
        assert_eq!((t.seen, t.limits[0].pct, t.limits[1].reset), (7, 41.2, 5));
        assert_eq!(status("{}", 7), (None, "Claude".into()));
    }
}
