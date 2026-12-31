// Aplica un cambio a la selección o, si no hay, a todo el archivo.
fn cambiar(nuevo) {
    if selection() == "" { set_text(nuevo); } else { replace_selection(nuevo); }
}
fn entrada() {
    if selection() == "" { text() } else { selection() }
}
fn unir(lineas) {
    let t = "";
    let primera = true;
    for l in lineas {
        if !primera { t += "\n"; }
        t += l;
        primera = false;
    }
    t
}
fn ordenar() {
    let l = entrada().split("\n");
    l.sort();
    cambiar(unir(l));
}
fn sin_repetidas() {
    let vistas = #{};
    let l = [];
    for x in entrada().split("\n") {
        if !(x in vistas) { vistas[x] = true; l.push(x); }
    }
    cambiar(unir(l));
}
fn mayusculas() { cambiar(entrada().to_upper()); }
fn minusculas() { cambiar(entrada().to_lower()); }
fn limpiar() {
    let l = [];
    for x in entrada().split("\n") {
        while x.ends_with(" ") || x.ends_with("\t") { x.pop(); }
        l.push(x);
    }
    cambiar(unir(l));
}
fn contar() {
    let t = entrada();
    let palabras = 0;
    for p in t.split() { if p != "" { palabras += 1; } }
    message(`${palabras} palabras, ${t.split("\n").len()} líneas, ${t.len()} caracteres`);
}
