#!/usr/bin/env bash
# Compila Termita en AlmaLinux 9 (glibc 2.34), para que el binario funcione en
# distribuciones más antiguas que la del equipo. Necesita Docker.
#
#   packaging/build.sh      # deja el binario en dist/termita
set -euo pipefail
cd "$(dirname "$0")/.."

RUST_VERSION=1.101.0

mkdir -p dist
docker run --rm \
    -v "$PWD:/src:ro" -v "$PWD/dist:/out" -w /src \
    -e RUST_VERSION="$RUST_VERSION" -e OWNER="$(id -u):$(id -g)" \
    -e CARGO_TARGET_DIR=/build -e CARGO_PROFILE_RELEASE_STRIP=symbols \
    almalinux:9 bash -euo pipefail -c '
        dnf install -yq gcc
        curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs |
            sh -s -- -yq --profile minimal --default-toolchain "$RUST_VERSION"
        . "$HOME/.cargo/env"
        cargo build --release --locked
        install -m755 /build/release/termita /out/termita
        chown "$OWNER" /out/termita
    '
