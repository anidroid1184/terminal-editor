# tx

Un editor de código que vive en la terminal. Explorador de archivos con iconos, colores por lenguaje, terminal integrada, búsqueda en todo el proyecto y extensiones, en un solo archivo de unos 5 MB hecho en Rust.

No tiene modos como vim: los atajos son los de siempre (Ctrl+S, Ctrl+Z, Ctrl+P) y todo lo demás se encuentra con **F1**.

## Instalar

Linux, macOS y Android con [Termux](https://termux.dev):

```sh
curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh
```

El mismo comando sirve para actualizar. Windows: descarga [tx-x86_64-pc-windows-msvc.exe](https://raw.githubusercontent.com/anidroid1184/terminal-editor/descargas/tx-x86_64-pc-windows-msvc.exe) y ábrelo desde Windows Terminal.

Con Rust: `cargo install --git https://github.com/anidroid1184/terminal-editor`

## Usar

```sh
tx                 # abre la carpeta actual
tx proyecto/       # abre una carpeta
tx main.py:20      # abre un archivo en la línea 20
```

| Atajo | Qué hace |
| --- | --- |
| Ctrl+P | Abrir un archivo por su nombre |
| F1 | Buscar cualquier comando |
| Alt+F | Buscar texto en todo el proyecto |
| Alt+O | Ir a una función o clase |
| Ctrl+E | Explorador: `n` crea, `r` renombra, `d` borra |
| Ctrl+J | Terminal |
| Alt+X | Buscar e instalar extensiones |
| F5 | Ejecutar el archivo abierto |
| Ctrl+F / Ctrl+R | Buscar / reemplazar |
| F6 | Logos de Nerd Font o insignias de dos letras |

Los logos necesitan que tu terminal use una [Nerd Font](https://www.nerdfonts.com). Sin ella, tx muestra insignias de color.

## Extensiones

**Alt+X** busca e instala desde [Open VSX](https://open-vsx.org), la tienda abierta con el mismo formato de VS Code. También se puede desde la línea de comandos:

```sh
tx ext buscar dracula
tx ext instalar dracula-theme.theme-dracula
tx ext instalar archivo.vsix
```

tx aprovecha los **temas, lenguajes (colores) y snippets**. Los que ya tienes en `~/.vscode/extensions` aparecen solos. Las extensiones que son programas en JavaScript necesitan VS Code; tx avisa y no las instala.

No usa la tienda de Microsoft porque sus términos solo la permiten en productos de Microsoft.

Los comandos nuevos se escriben en [Rhai](https://rhai.rs), un lenguaje parecido a JavaScript:

```sh
tx ext nueva mi-extension
```

```js
fn saludar() {
    message(`Hola desde la línea ${line()} de ${file()}`);
}
```

Funciones disponibles: `text`, `set_text`, `selection`, `replace_selection`, `file`, `language`, `folder`, `line`, `message`, `terminal`, `open`, `command` y `quote`. Una extensión puede ejecutar comandos en tu terminal, así que instala solo las que conozcas.

## Qué falta

- Servidores de lenguaje (LSP): errores mientras escribes, ir a la definición y autocompletado inteligente. Hoy solo completa con palabras del archivo.
- Varios cursores, pantalla dividida y depurador.
- Archivos que no estén en UTF-8.

## Desarrollo

```sh
cargo run -- .
cargo test
tx --medir archivo   # cuánto tarda en pintar la primera pantalla
```

La demo de `docs/` es el mismo editor compilado a WebAssembly:

```sh
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/tx.wasm docs/
```

`docs/iconos.woff2` es un recorte de [Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts).
