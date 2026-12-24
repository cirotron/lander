#!/bin/sh
# Compila el juego a WebAssembly y deja el sitio listo para publicar en dist/.
set -eu
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"
cargo build --release --target wasm32-unknown-unknown
mkdir -p dist
cp web/index.html web/gl.js LICENSE NOTICE dist/
cp "$target/wasm32-unknown-unknown/release/lander.wasm" dist/
echo "Listo: dist/"
