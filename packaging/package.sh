#!/usr/bin/env bash
# Empaqueta dist/termita (ver build.sh) en .deb, .rpm, Arch, AppImage y .tar.gz.
#
#   packaging/package.sh    # deja los archivos en dist/packages
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(packaging/version.sh)"
export VERSION

rm -rf dist/root dist/packages dist/appdir dist/tar
tools=dist/tools root=dist/root out=dist/packages
mkdir -p "$tools" "$out"

# fetch <url> <sha256> <archivo>: descarga y comprueba la suma.
fetch() {
    if ! echo "$2  $tools/$3" | sha256sum -c --status 2> /dev/null; then
        curl -fsSL --retry 3 -o "$tools/$3" "$1"
        echo "$2  $tools/$3" | sha256sum -c --quiet
    fi
}

fetch https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Linux_x86_64.tar.gz \
    494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15 nfpm.tar.gz
fetch https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 appimagetool
fetch https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d runtime
tar -xzf "$tools/nfpm.tar.gz" -C "$tools" nfpm
chmod +x "$tools/appimagetool"

# Mismos archivos que `make install`, más la licencia.
make --no-print-directory install CARGO=true BIN=dist/termita \
    DESTDIR="$PWD/$root" PREFIX=/usr
install -Dm644 LICENSE "$root/usr/share/licenses/termita/LICENSE"

"$tools/nfpm" package -f packaging/nfpm.yaml -p deb -t "$out/termita_${VERSION}_amd64.deb"
"$tools/nfpm" package -f packaging/nfpm.yaml -p rpm -t "$out/termita-${VERSION}.x86_64.rpm"
"$tools/nfpm" package -f packaging/nfpm.yaml -p archlinux -t "$out/termita-${VERSION}-x86_64.pkg.tar.zst"

# .tar.gz: carpeta con bin/ y share/, para copiar en ~/.local o /usr/local.
name="termita-${VERSION}-linux-x86_64"
mkdir -p dist/tar
cp -R "$root/usr" "dist/tar/$name"
tar -C dist/tar --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"

# AppImage. No incluye bibliotecas: usa las del sistema.
cp -R "$root" dist/appdir
ln -s usr/bin/termita dist/appdir/AppRun
cp assets/termita.desktop dist/appdir/
cp assets/termita-256.png dist/appdir/termita.png
ARCH=x86_64 "$tools/appimagetool" --appimage-extract-and-run --no-appstream \
    --runtime-file "$tools/runtime" dist/appdir "$out/Termita-${VERSION}-x86_64.AppImage"

(cd "$out" && sha256sum -- * > SHA256SUMS && cat SHA256SUMS)
