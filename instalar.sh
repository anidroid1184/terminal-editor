#!/bin/sh
# Instala el editor en Linux, macOS o Android (Termux).
#   Versión en Rust (tx):
#     curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh
#   Versión en Blood (txb):
#     curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh -s -- blood
set -eu

repo=anidroid1184/terminal-editor
base="${TX_DESCARGAS:-https://raw.githubusercontent.com/$repo/descargas}"
falla() { echo "No se pudo instalar: $*" >&2; exit 1; }

# Todo va en una función para que una descarga cortada no ejecute medio script.
principal() {
  sistema="$(uname -s)-$(uname -m)"
  case "${1:-rust}" in
    rust)
      n=tx
      case "$sistema" in
        Linux-x86_64) t=x86_64-unknown-linux-musl ;;
        Linux-aarch64 | Linux-arm64) t=aarch64-unknown-linux-musl ;;
        Darwin-arm64) t=aarch64-apple-darwin ;;
        Darwin-x86_64) t=x86_64-apple-darwin ;;
        *) falla "no hay versión para $sistema" ;;
      esac ;;
    blood)
      n=txb
      [ -z "${TERMUX_VERSION:-}" ] || falla "la versión en Blood no corre en Android; instala la de Rust"
      case "$sistema" in
        Linux-x86_64) t=linux-x86_64 ;;
        Linux-aarch64 | Linux-arm64) t=linux-arm64 ;;
        Darwin-arm64) t=macos-arm64 ;;
        *) falla "la versión en Blood no existe para $sistema; instala la de Rust" ;;
      esac ;;
    *) falla "no conozco la versión \"$1\"; usa rust o blood" ;;
  esac
  if [ -n "${TERMUX_VERSION:-}" ]; then dir="$PREFIX/bin"; else dir="${TX_DIR:-$HOME/.local/bin}"; fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT

  echo "Descargando $n…"
  curl -fsSL "$base/SHA256SUMS" -o "$tmp/sumas" || falla "GitHub no respondió con los archivos; revisa tu conexión e intenta de nuevo"
  curl -fL --progress-bar "$base/$n-$t" -o "$tmp/$n" || falla "la descarga se cortó"
  quiero=$(awk -v f="$n-$t" '$2 == f { print $1 }' "$tmp/sumas")
  if command -v sha256sum >/dev/null; then tengo=$(sha256sum "$tmp/$n"); else tengo=$(shasum -a 256 "$tmp/$n"); fi
  [ -n "$quiero" ] && [ "$quiero" = "${tengo%% *}" ] || falla "la descarga llegó dañada; intenta de nuevo"

  chmod +x "$tmp/$n"
  "$tmp/$n" --version >/dev/null || falla "$n no arranca en este sistema$([ $n = tx ] || echo "; necesita Ubuntu 22.04 o más nuevo, o prueba la versión en Rust")"
  mkdir -p "$dir"
  # Se copia al lado y se renombra: así se puede actualizar con el editor abierto.
  cp "$tmp/$n" "$dir/.$n.nuevo"
  mv -f "$dir/.$n.nuevo" "$dir/$n"
  echo "Listo: $("$dir/$n" --version) quedó en $dir/$n"

  case ":$PATH:" in
    *":$dir:"*) echo "Escribe $n dentro de la carpeta de un proyecto para empezar." ;;
    *)
      case "${SHELL:-}" in
        */zsh) rc="$HOME/.zshrc" ;;
        */fish) rc="" ;;
        *) rc="$HOME/.bashrc" ;;
      esac
      if [ -n "$rc" ]; then
        linea="export PATH=\"$dir:\$PATH\""
        grep -qsF "$linea" "$rc" || printf '\n# editor tx\n%s\n' "$linea" >> "$rc"
        echo "Agregué $dir a tu PATH en $rc. Abre una terminal nueva y escribe $n."
      else
        echo "Agrega $dir a tu PATH y escribe $n."
      fi ;;
  esac
}
principal "$@"
