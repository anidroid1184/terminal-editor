# tx

A code editor that lives in the terminal and opens instantly. It comes with a file explorer with icons, syntax colors, an integrated terminal, project-wide search, VS Code extensions and the weekly usage of your AI tools.

![A Rust file open in tx, with the explorer on the left and the terminal below](docs/capturas/editor.png)

There are two versions that do the same thing:

| | Rust | Blood |
| --- | --- | --- |
| Command | `tx` | `txb` |
| Code | [`src/`](src) | [`blood/src/`](blood/src) |
| Linux and macOS | Yes | Yes, except Intel Macs |
| Android (Termux) and Windows | Yes | No |
| Your own extensions in Rhai | Yes | No: the text tools and the run-file command are built in |

The interface and the command names are in Spanish for now.

## Why it exists

VS Code is comfortable but heavy: it takes a while to open and uses a lot of memory. Terminal editors are fast, but almost all of them ask you to learn another way of typing. tx aims for the best of both: familiar shortcuts (Ctrl+S, Ctrl+Z, Ctrl+P), files in view, themes and languages from the store, and no waiting. Anything you do not remember can be found with **F1**.

It is also an experiment in a terminal for working with AI. That work is usually split between the editor, a console with Claude Code or Codex, and each service's page to see how much usage is left. Here everything fits in one window: you open those tools in the integrated terminal and see the week's usage with **Alt+U**.

The second version is written in [Blood](https://github.com/anomalyco/blood), a new language. Writing the same program in both makes it possible to compare the languages with something real instead of a toy example.

## Install

Rust version, for Linux, macOS and Android with [Termux](https://termux.dev):

```sh
curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh
```

Blood version, for Linux (Ubuntu 22.04 or later) and Macs with Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh -s -- blood
```

They can live side by side, and the same command updates them. They are installed in `~/.local/bin`. To remove them, delete `~/.local/bin/tx` or `~/.local/bin/txb`; the settings are in `~/.config/tx`.

On Windows, download [tx-x86_64-pc-windows-msvc.exe](https://raw.githubusercontent.com/anidroid1184/terminal-editor/descargas/tx-x86_64-pc-windows-msvc.exe) and open it from Windows Terminal.

## Use

```sh
tx                 # opens the current folder
tx project/        # opens a folder
tx main.py:20      # opens a file at line 20
```

In the Blood version the command is `txb`; everything else is the same.

The start screen of the Blood version, with the main shortcuts:

![Start screen of txb with the list of shortcuts](docs/capturas/blood.png)

| Shortcut | What it does |
| --- | --- |
| Ctrl+P | Open a file by name |
| F1 | Find any command |
| Alt+F | Search text in the whole project |
| Alt+O | Go to a function or class |
| Ctrl+E | Explorer: `n` creates, `r` renames, `d` deletes |
| Ctrl+J | Terminal |
| F8 | Go to the next error |
| Alt+Enter | Quick fixes for that error |
| Alt+Shift+F | Format the file |
| F12 | Go to the definition; with Shift, where it is used |
| Alt+R | Rename across the whole project |
| Alt+I | Explain what is under the cursor |
| Alt+X | Find and install extensions |
| Alt+U | Weekly usage of your AI tools |
| F5 | Run the open file |
| Ctrl+F / Ctrl+R | Find / replace |
| F6 | Nerd Font logos or two-letter badges |

The shortcuts for errors, formatting and definitions work with an [extension](#extensions) that knows that language.

The logos need your terminal to use a [Nerd Font](https://www.nerdfonts.com). Without one, tx shows colored badges.

### The explorer follows the terminal

If you change folders with `cd` in the integrated terminal, the explorer shows that folder, and search and Git move there too. Open files stay open. To stop it from following the terminal, press F1 and search for "seguir" (follow).

![The terminal entered the web folder and the explorer shows its files](docs/capturas/seguir.png)

### Search the project

**Alt+F** searches every file as you type. Enter opens the result at its line.

![Results of searching for the word temperatura in the whole project](docs/capturas/buscar.png)

### Commands

**F1** finds any action by its name and reminds you of its shortcut.

![List of commands filtered by the word term](docs/capturas/comandos.png)

## Extensions

**Alt+X** searches and installs from [Open VSX](https://open-vsx.org), the open store with the same format as VS Code. You can also do it from the command line, where `buscar` is search, `instalar` is install and `quitar` is remove:

```sh
tx ext buscar dracula
tx ext instalar dracula-theme.theme-dracula
tx ext instalar file.vsix
tx ext quitar dracula-theme.theme-dracula
```

![Searching for dracula in the store, with author and downloads](docs/capturas/extensiones.png)

**Themes, languages and snippets** work, and so do extensions that are **JavaScript programs**: they check for errors, complete code, format and suggest fixes.

### JavaScript extensions

tx runs them with [Node.js](https://nodejs.org) in a separate process, so the editor opens just as fast. It offers its own version of the VS Code API with what makes sense in a terminal.

Here Ruff found a name that does not exist. The message appears below, F8 jumps to the next one and Alt+Enter suggests fixes:

![A Python file with two problems marked and the error message below](docs/capturas/errores.png)

And here TypeScript completes the fields of an object:

![TypeScript suggestions for the fields sensor and temperatura](docs/capturas/completar.png)

**What you need.** Node.js 18 or later; some ask for 20. On Ubuntu 24.04 or later, `sudo apt install nodejs npm` is enough; on earlier versions, download it from [nodejs.org](https://nodejs.org/en/download). Without Node, everything else works the same.

**Tested:**

| Extension | What for |
| --- | --- |
| `charliermarsh.ruff` | Python errors and formatting |
| `dbaeumer.vscode-eslint` | JavaScript errors, if your project uses ESLint |
| `esbenp.prettier-vscode` | Formatting for JavaScript, HTML, CSS, JSON and Markdown |
| `vscode.typescript-language-features` | Completion, definitions and renaming in JavaScript and TypeScript |
| `rust-lang.rust-analyzer` | The same for Rust |
| `redhat.vscode-yaml`, `vscode.css-language-features`, `vscode.json-language-features` | Errors and suggestions in YAML, CSS and JSON |
| `streetsidesoftware.code-spell-checker` | Spelling |
| `editorconfig.editorconfig`, `formulahendry.auto-rename-tag` | Project style and HTML tags |

**What does not work.** Anything that needs a graphical window: pages inside the editor, side panels, debugger, notebooks and decorations over the text. An extension that depends on those may install and only partly work.

**Trust.** An extension is a program with the same permissions as you. That is why, the first time you open a folder, tx asks whether they may run there; you answer with Alt+M. Install only the ones you know.

**Settings.** F1 and "configuración" (settings) opens `settings.json`, with the same options as VS Code. For example, to format on save:

```json
{
  "editor.formatOnSave": true,
  "[python]": { "editor.defaultFormatter": "charliermarsh.ruff" }
}
```

From what you already have in `~/.vscode/extensions`, only themes, languages and snippets are used. Programs are installed from tx.

### Themes

Themes are previewed as you move through the list with the arrow keys, before you choose. This is Papel (Paper), the light one that is included:

![The editor with the light theme Papel](docs/capturas/temas.png)

It does not use the Microsoft store because its terms only allow it in Microsoft products.

### Your own extensions

In the Rust version, new commands are written in [Rhai](https://rhai.rs), a language similar to JavaScript. `tx ext nueva` creates a new one:

```sh
tx ext nueva my-extension
```

```js
fn greet() {
    message(`Hello from line ${line()} of ${file()}`);
}
```

Available functions: `text`, `set_text`, `selection`, `replace_selection`, `file`, `language`, `folder`, `line`, `message`, `terminal`, `open`, `command` and `quote`. An extension can run commands in your terminal, so install only the ones you know.

## AI usage

**Alt+U** shows how much you have used each tool in the last 7 days: tokens per day, models and plan limits. The same appears on the command line with `tx uso`.

![Weekly usage of Claude Code, Codex, Gemini CLI and Cursor, with sample data](docs/capturas/uso.png)

*Sample data.*

| Tool | Tokens per day | Plan limits | Where it comes from |
| --- | --- | --- | --- |
| Claude Code | Yes | Yes, with `tx uso conectar` | `~/.claude/projects` and its status line |
| Codex | Yes | Yes | `~/.codex/sessions` |
| Gemini CLI | Yes | It does not store them | `~/.gemini/tmp` |
| Cursor | Yes, with an exported CSV | No | The CSV in `~/Descargas` or `~/Downloads` |

- **Claude Code** only gives the percentages to its [status line](https://code.claude.com/docs/en/statusline), and only on Pro plans or higher. `tx uso conectar` adds that line to `~/.claude/settings.json` without touching the rest. If you already have your own, it does not replace it.
- **Cursor** has no official way to read the usage of a personal account. At [cursor.com/dashboard](https://cursor.com/dashboard), open Usage, press Export CSV and leave the file in Downloads.

Everything is read from your computer and nothing is sent to the internet. Tokens count only what was done on that computer; the percentages are for the whole account.

## Clone and build

```sh
git clone https://github.com/anidroid1184/terminal-editor
cd terminal-editor
```

**Rust.** You need [Rust](https://rustup.rs) and nothing else:

```sh
cargo run -- .
cargo test
cargo build --release      # output in target/release/tx
```

**Blood.** You need Clang 16 or later and Blood 0.0.28, which you can download from [its published releases](https://github.com/anomalyco/blood/releases/tag/v0.0.28). The language changes quickly, so another version may need adjustments:

```sh
cd blood
blood test
blood build --release -o txb
./txb ..
```

**Extension engine.** It is in [`js/motor.js`](js/motor.js) and both versions use it. After changing it, test it and copy it to the Blood version:

```sh
node js/prueba.js
sh blood/motor.sh
```

**Web demo.** `docs/` is the Rust version compiled to WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/tx.wasm docs/
python3 -m http.server -d docs
```

Every change to `main` is tested and built in GitHub Actions. The binaries are left in the [`descargas`](https://github.com/anidroid1184/terminal-editor/tree/descargas) branch, where the installer downloads them from and checks their SHA-256 hash.

## How it is made

- **It paints first.** The first screen appears before it walks the project, reads Git or loads extensions. That happens in other threads.
- **It writes only what changes.** It compares each screen with the previous one and sends the terminal only the cells that differ.
- **It colors what is visible.** Opening a 50 MB file does not force it to analyze the whole thing.
- **Extensions run apart.** They run in Node and talk to the editor through messages. If one gets stuck, the editor keeps responding.
- **It does not lose work.** If the window closes, whatever you had not saved is kept in `~/.config/tx/recuperado`.

Time to the first screen, measured with `--medir` on a Linux test machine:

| | Rust | Blood |
| --- | --- | --- |
| Normal code file | 0.3 ms | 0.6 ms |
| 50 MB file | 170 ms | 220 ms |
| Program size | 6 MB | 3.6 MB |

Measure it on your computer with `tx --medir file` or `txb --medir file`.

## Contributing and security

Every change goes through a pull request with automatic checks: commit messages, versions, secrets, vulnerable packages and code analysis. [CONTRIBUTING.md](CONTRIBUTING.md) explains the rules and [SECURITY.md](SECURITY.md) how to report a vulnerability.

## Roadmap

- **Design:** more built-in themes, better visual details and a start screen with recent projects.
- **Extensions:** cover more of the VS Code API, starting with the side panels.
- **Editing:** multiple cursors and split screen.
- **Later:** a debugger, and files that are not in UTF-8.

If something fails or you want to suggest an idea, open an [issue](https://github.com/anidroid1184/terminal-editor/issues).

`docs/iconos.woff2` is a subset of [Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts).
