#!/usr/bin/env bash
# Escribe la versión de Cargo.toml. Con una etiqueta (v1.2.3) como argumento,
# falla si no coincide.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)"
[ -n "$version" ] || { echo "No se encuentra la versión en Cargo.toml" >&2; exit 1; }
if [ $# -gt 0 ] && [ "$1" != "v$version" ]; then
    echo "La etiqueta $1 no coincide con la versión de Cargo.toml ($version)" >&2
    exit 1
fi
echo "$version"
