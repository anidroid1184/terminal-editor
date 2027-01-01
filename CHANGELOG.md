# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Each version links to the code as it was at that point.

## [Unreleased]

### Changed

- The README is now in English.

### Security

- Automatic checks on every change: commit messages, versions, secrets, packages with known vulnerabilities and code analysis.

## [0.3.0] - 2027-01-01

### Added

- JavaScript extensions, which run in Node.js in a separate process: errors, completion, formatting, definitions, renaming and quick fixes.
- Permission question the first time extensions would run in a folder.
- The explorer follows the integrated terminal when you change folders with `cd`.
- All of the above in both versions, Rust and Blood.

## [0.2.0] - 2026-12-31

### Added

- Extension store, with Open VSX: themes, languages and snippets.
- VS Code grammars for syntax colors.
- Installation with `curl`.
- Second version of the editor, `txb`, written in Blood.
- Weekly usage of Claude Code, Codex, Gemini CLI and Cursor, with Alt+U and `tx uso`.
- Syntax colors for Blood files.
- Screenshots in the README.

### Changed

- Both macOS binaries are built on a single machine.

## [0.1.0] - 2026-12-31

### Added

- First version of `tx`, in Rust: file explorer with icons, syntax colors, integrated terminal, project-wide search and a command list with F1.
- Your own extensions in Rhai.
- Web demo compiled to WebAssembly.

### Fixed

- Alignment of the folder icons.

[Unreleased]: https://github.com/anidroid1184/terminal-editor/compare/789ab4924f25...HEAD
[0.3.0]: https://github.com/anidroid1184/terminal-editor/tree/789ab4924f2568c9a42217a97d1f3c940eb92b6f
[0.2.0]: https://github.com/anidroid1184/terminal-editor/tree/b2f605e551b58d54835945d93b645284b45a476f
[0.1.0]: https://github.com/anidroid1184/terminal-editor/tree/3af363a6284574e7bb78888bfb71cc2e2c56d66b
