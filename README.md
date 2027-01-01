# tx

Un editor de código que vive en la terminal y abre al instante. Trae explorador de archivos con iconos, colores por lenguaje, terminal integrada, búsqueda en todo el proyecto, extensiones de VS Code y el uso semanal de tus herramientas de IA.

![Un archivo de Rust abierto en tx, con el explorador a la izquierda y la terminal abajo](docs/capturas/editor.png)

Hay dos versiones que hacen lo mismo:

| | Rust | Blood |
| --- | --- | --- |
| Comando | `tx` | `txb` |
| Código | [`src/`](src) | [`blood/src/`](blood/src) |
| Linux y macOS | Sí | Sí, menos Mac con Intel |
| Android (Termux) y Windows | Sí | No |
| Extensiones propias en Rhai | Sí | No: trae incluidas las herramientas de texto y ejecutar archivo |

## Por qué existe

VS Code es cómodo pero pesado: tarda en abrir y ocupa mucha memoria. Los editores de terminal son rápidos, pero casi todos piden aprender otra forma de escribir. tx busca lo mejor de los dos: atajos conocidos (Ctrl+S, Ctrl+Z, Ctrl+P), archivos a la vista, temas y lenguajes de la tienda, y nada de espera. Todo lo que no recuerdes se encuentra con **F1**.

También es un experimento de terminal para trabajar con IA. Ese trabajo suele repartirse entre el editor, una consola con Claude Code o Codex y la página de cada servicio para saber cuánto uso queda. Aquí todo cabe en una ventana: abres esas herramientas en la terminal integrada y ves el uso de la semana con **Alt+U**.

La segunda versión está hecha en [Blood](https://github.com/anomalyco/blood), un lenguaje nuevo. Escribir el mismo programa en los dos permite comparar los lenguajes con algo real y no con un ejemplo de juguete.

## Instalar

Versión en Rust, para Linux, macOS y Android con [Termux](https://termux.dev):

```sh
curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh
```

Versión en Blood, para Linux (Ubuntu 22.04 o más nuevo) y Mac con Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh -s -- blood
```

Pueden convivir, y el mismo comando sirve para actualizar. Quedan en `~/.local/bin`. Para quitarlas, borra `~/.local/bin/tx` o `~/.local/bin/txb`; la configuración está en `~/.config/tx`.

En Windows descarga [tx-x86_64-pc-windows-msvc.exe](https://raw.githubusercontent.com/anidroid1184/terminal-editor/descargas/tx-x86_64-pc-windows-msvc.exe) y ábrelo desde Windows Terminal.

## Usar

```sh
tx                 # abre la carpeta actual
tx proyecto/       # abre una carpeta
tx main.py:20      # abre un archivo en la línea 20
```

En la versión de Blood el comando es `txb`; lo demás es igual.

La pantalla de inicio de la versión en Blood, con los atajos principales:

![Pantalla de inicio de txb con la lista de atajos](docs/capturas/blood.png)

| Atajo | Qué hace |
| --- | --- |
| Ctrl+P | Abrir un archivo por su nombre |
| F1 | Buscar cualquier comando |
| Alt+F | Buscar texto en todo el proyecto |
| Alt+O | Ir a una función o clase |
| Ctrl+E | Explorador: `n` crea, `r` renombra, `d` borra |
| Ctrl+J | Terminal |
| F8 | Ir al siguiente error |
| Alt+Enter | Arreglos rápidos para ese error |
| Alt+Shift+F | Dar formato al archivo |
| F12 | Ir a la definición; con Shift, dónde se usa |
| Alt+R | Cambiar un nombre en todo el proyecto |
| Alt+I | Explicar lo que está bajo el cursor |
| Alt+X | Buscar e instalar extensiones |
| Alt+U | Uso semanal de tus herramientas de IA |
| F5 | Ejecutar el archivo abierto |
| Ctrl+F / Ctrl+R | Buscar / reemplazar |
| F6 | Logos de Nerd Font o insignias de dos letras |

Los atajos de errores, formato y definiciones funcionan con una [extensión](#extensiones) que sepa de ese lenguaje.

Los logos necesitan que tu terminal use una [Nerd Font](https://www.nerdfonts.com). Sin ella, tx muestra insignias de color.

### El explorador sigue a la terminal

Si en la terminal integrada cambias de carpeta con `cd`, el explorador muestra esa carpeta, y la búsqueda y Git también se mueven allí. Los archivos abiertos se quedan. Para que no siga a la terminal, pulsa F1 y busca "seguir".

![La terminal entró a la carpeta web y el explorador muestra sus archivos](docs/capturas/seguir.png)

### Buscar en el proyecto

**Alt+F** busca en todos los archivos mientras escribes. Enter abre el resultado en su línea.

![Resultados de buscar la palabra temperatura en todo el proyecto](docs/capturas/buscar.png)

### Comandos

**F1** encuentra cualquier acción por su nombre y recuerda su atajo.

![Lista de comandos filtrada por la palabra term](docs/capturas/comandos.png)

## Extensiones

**Alt+X** busca e instala desde [Open VSX](https://open-vsx.org), la tienda abierta con el mismo formato de VS Code. También se puede desde la línea de comandos:

```sh
tx ext buscar dracula
tx ext instalar dracula-theme.theme-dracula
tx ext instalar archivo.vsix
tx ext quitar dracula-theme.theme-dracula
```

![Búsqueda de dracula en la tienda, con autor y descargas](docs/capturas/extensiones.png)

Sirven los **temas, lenguajes y snippets**, y también las extensiones que son **programas en JavaScript**: revisan errores, completan código, dan formato y proponen arreglos.

### Extensiones en JavaScript

tx las corre con [Node.js](https://nodejs.org) en un proceso aparte, así que el editor abre igual de rápido. Ofrece una versión propia de la API de VS Code con lo que tiene sentido en una terminal.

Aquí Ruff encontró un nombre que no existe. El mensaje sale abajo, F8 salta al siguiente y Alt+Enter propone arreglos:

![Un archivo de Python con dos problemas marcados y el mensaje del error abajo](docs/capturas/errores.png)

Y aquí TypeScript completa los campos de un objeto:

![Propuestas de TypeScript para los campos sensor y temperatura](docs/capturas/completar.png)

**Qué necesitas.** Node.js 18 o más nuevo; algunas piden 20. En Ubuntu 24.04 o más nuevo basta con `sudo apt install nodejs npm`; en versiones anteriores descárgalo de [nodejs.org](https://nodejs.org/en/download). Sin Node, lo demás funciona igual.

**Probadas:**

| Extensión | Para qué |
| --- | --- |
| `charliermarsh.ruff` | Errores y formato de Python |
| `dbaeumer.vscode-eslint` | Errores de JavaScript, si tu proyecto usa ESLint |
| `esbenp.prettier-vscode` | Formato de JavaScript, HTML, CSS, JSON y Markdown |
| `vscode.typescript-language-features` | Completar, definiciones y renombrar en JavaScript y TypeScript |
| `rust-lang.rust-analyzer` | Lo mismo para Rust |
| `redhat.vscode-yaml`, `vscode.css-language-features`, `vscode.json-language-features` | Errores y propuestas en YAML, CSS y JSON |
| `streetsidesoftware.code-spell-checker` | Ortografía |
| `editorconfig.editorconfig`, `formulahendry.auto-rename-tag` | Estilo del proyecto y etiquetas de HTML |

**Qué no funciona.** Lo que necesita una ventana gráfica: páginas dentro del editor, paneles laterales, depurador, cuadernos y decoraciones sobre el texto. Una extensión que dependa de eso puede instalarse y servir solo en parte.

**Confianza.** Una extensión es un programa con los mismos permisos que tú. Por eso la primera vez que abres una carpeta tx pregunta si pueden correr ahí; respondes con Alt+M. Instala solo las que conozcas.

**Ajustes.** F1 y "configuración" abre `settings.json`, con las mismas opciones de VS Code. Por ejemplo, para dar formato al guardar:

```json
{
  "editor.formatOnSave": true,
  "[python]": { "editor.defaultFormatter": "charliermarsh.ruff" }
}
```

De lo que ya tengas en `~/.vscode/extensions` se usan solos los temas, lenguajes y snippets. Los programas se instalan desde tx.

### Temas

Los temas se prueban al recorrer la lista con las flechas, antes de elegir. Este es Papel, el claro que viene incluido:

![El editor con el tema claro Papel](docs/capturas/temas.png)

No usa la tienda de Microsoft porque sus términos solo la permiten en productos de Microsoft.

### Extensiones propias

En la versión de Rust, los comandos nuevos se escriben en [Rhai](https://rhai.rs), un lenguaje parecido a JavaScript:

```sh
tx ext nueva mi-extension
```

```js
fn saludar() {
    message(`Hola desde la línea ${line()} de ${file()}`);
}
```

Funciones disponibles: `text`, `set_text`, `selection`, `replace_selection`, `file`, `language`, `folder`, `line`, `message`, `terminal`, `open`, `command` y `quote`. Una extensión puede ejecutar comandos en tu terminal, así que instala solo las que conozcas.

## Uso de IA

**Alt+U** muestra cuánto has usado cada herramienta en los últimos 7 días: tokens por día, modelos y límites del plan. Lo mismo sale en la línea de comandos con `tx uso`.

![Uso semanal de Claude Code, Codex, Gemini CLI y Cursor, con datos de ejemplo](docs/capturas/uso.png)

*Datos de ejemplo.*

| Herramienta | Tokens por día | Límites del plan | De dónde sale |
| --- | --- | --- | --- |
| Claude Code | Sí | Sí, con `tx uso conectar` | `~/.claude/projects` y su barra de estado |
| Codex | Sí | Sí | `~/.codex/sessions` |
| Gemini CLI | Sí | No los guarda | `~/.gemini/tmp` |
| Cursor | Sí, con un CSV exportado | No | El CSV en `~/Descargas` o `~/Downloads` |

- **Claude Code** solo entrega los porcentajes a su [barra de estado](https://code.claude.com/docs/en/statusline), y solo en planes Pro o superiores. `tx uso conectar` agrega esa barra a `~/.claude/settings.json` sin tocar lo demás. Si ya tienes una propia, no la reemplaza.
- **Cursor** no ofrece una forma oficial de leer el uso de una cuenta personal. En [cursor.com/dashboard](https://cursor.com/dashboard) abre Usage, pulsa Export CSV y deja el archivo en Descargas.

Todo se lee de tu equipo y nada se envía a internet. Los tokens cuentan solo lo hecho en ese equipo; los porcentajes son de toda la cuenta.

## Clonar y compilar

```sh
git clone https://github.com/anidroid1184/terminal-editor
cd terminal-editor
```

**Rust.** Necesitas [Rust](https://rustup.rs) y nada más:

```sh
cargo run -- .
cargo test
cargo build --release      # queda en target/release/tx
```

**Blood.** Necesitas Clang 16 o más nuevo y Blood 0.0.28, que se descarga de [sus versiones publicadas](https://github.com/anomalyco/blood/releases/tag/v0.0.28). El lenguaje cambia rápido, así que otra versión puede pedir ajustes:

```sh
cd blood
blood test
blood build --release -o txb
./txb ..
```

**Motor de extensiones.** Está en [`js/motor.js`](js/motor.js) y lo usan las dos versiones. Después de cambiarlo, pruébalo y cópialo a la versión de Blood:

```sh
node js/prueba.js
sh blood/motor.sh
```

**Demo web.** `docs/` es la versión de Rust compilada a WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/tx.wasm docs/
python3 -m http.server -d docs
```

Cada cambio en `main` se prueba y compila en GitHub Actions. Los binarios quedan en la rama [`descargas`](https://github.com/anidroid1184/terminal-editor/tree/descargas), de donde los baja el instalador, que revisa su firma SHA-256.

## Cómo está hecho

- **Pinta primero.** La primera pantalla sale antes de recorrer el proyecto, leer Git o cargar extensiones. Eso ocurre en otros hilos.
- **Escribe solo lo que cambia.** Compara cada pantalla con la anterior y manda a la terminal únicamente las celdas distintas.
- **Colorea lo visible.** Abrir un archivo de 50 MB no obliga a analizarlo entero.
- **Las extensiones van aparte.** Corren en Node y hablan con el editor por mensajes. Si una se atasca, el editor sigue respondiendo.
- **No pierde trabajo.** Si se cierra la ventana, lo que no guardaste queda en `~/.config/tx/recuperado`.

Tiempo hasta la primera pantalla, medido con `--medir` en una máquina Linux de prueba:

| | Rust | Blood |
| --- | --- | --- |
| Archivo de código normal | 0,3 ms | 0,6 ms |
| Archivo de 50 MB | 170 ms | 220 ms |
| Tamaño del programa | 6 MB | 3,6 MB |

Mide en tu equipo con `tx --medir archivo` o `txb --medir archivo`.

## Planes

- **Diseño:** más temas propios, mejores detalles visuales y una pantalla de inicio con proyectos recientes.
- **Extensiones:** cubrir más partes de la API de VS Code, empezando por los paneles laterales.
- **Edición:** varios cursores y pantalla dividida.
- **Después:** depurador y archivos que no estén en UTF-8.

Si algo falla o quieres proponer una idea, abre un [issue](https://github.com/anidroid1184/terminal-editor/issues).

`docs/iconos.woff2` es un recorte de [Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts).
