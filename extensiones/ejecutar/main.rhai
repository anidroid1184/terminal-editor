fn archivo() {
    let f = quote(file());
    let orden = switch language() {
        "python" => `python3 ${f}`,
        "javascript" => `node ${f}`,
        "typescript" => `npx tsx ${f}`,
        "rust" => "cargo run",
        "go" => `go run ${f}`,
        "shellscript" => `bash ${f}`,
        "ruby" => `ruby ${f}`,
        "php" => `php ${f}`,
        "lua" => `lua ${f}`,
        "c" => `cc ${f} -o /tmp/tx-salida && /tmp/tx-salida`,
        "cpp" => `c++ ${f} -o /tmp/tx-salida && /tmp/tx-salida`,
        "makefile" => "make",
        _ => ""
    };
    if orden == "" {
        message(`No sé cómo ejecutar archivos de tipo ${language()}`);
    } else {
        command("save");
        terminal(orden);
    }
}
