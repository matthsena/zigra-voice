#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
perfil=release
opcoes=(--release)
if [[ ${1:-} == dev ]]; then perfil=debug; opcoes=(); fi
if [[ ${1:-} == testar ]]; then
    ./baixar_modelos.sh
    export ZIGRA_DISPOSITIVO=cpu
    source ./bibliotecas.sh
    exec cargo test --release --workspace -- --include-ignored
fi

if ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
    rustup target add wasm32-unknown-unknown
fi
if [[ $(wasm-bindgen --version 2>/dev/null || true) != 'wasm-bindgen 0.2.130' ]]; then
    cargo install wasm-bindgen-cli --version 0.2.130 --locked
fi
cargo build --locked "${opcoes[@]}" -p zigra-web --target wasm32-unknown-unknown
wasm="target/wasm32-unknown-unknown/$perfil/zigra_web.wasm"
pkg=web/static/pkg
if [[ ! -s "$pkg/zigra_web.js" || ! -s "$pkg/zigra_web_bg.wasm" || "$wasm" -nt "$pkg/zigra_web.js" || ! -e "$pkg/$perfil" ]]; then
    wasm-bindgen "$wasm" --target web --no-typescript --out-dir "$pkg"
    gzip -kf9 "$pkg/zigra_web_bg.wasm" "$pkg/zigra_web.js"
    rm -f "$pkg/debug" "$pkg/release"
    touch "$pkg/$perfil"
fi
cargo build --locked "${opcoes[@]}" -p zigra-voice
if [[ ${1:-} == build ]]; then exit 0; fi
./baixar_modelos.sh
source ./bibliotecas.sh
# Evita que cada thread de I/O retenha sua própria arena de memória na glibc.
export MALLOC_ARENA_MAX="${MALLOC_ARENA_MAX:-2}"
exec "target/$perfil/zigra-voice"
