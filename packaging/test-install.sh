#!/usr/bin/env bash
# Instala un paquete en un contenedor limpio y comprueba que Termita arranca:
# abre la ventana en una pantalla virtual y lanza `fish`. Necesita Docker.
#
#   packaging/test-install.sh debian:12 deb
#   (formatos: deb, rpm, arch, appimage, tar)
set -euo pipefail
cd "$(dirname "$0")/.."

[ $# -eq 2 ] || { echo "Uso: $0 <imagen> <deb|rpm|arch|appimage|tar>" >&2; exit 2; }

docker run --rm -i -v "$PWD/dist/packages:/packages:ro" -e FORMAT="$2" "$1" bash -euo pipefail <<'IN'
fail() { echo "ERROR: $*" >&2; exit 1; }
. /etc/os-release
export DEBIAN_FRONTEND=noninteractive
bin=/usr/bin/termita

# Cada paquete debe traer por sí mismo todo lo que necesita. Sin stdin: el
# gestor de paquetes se comería el resto de este script.
install_package() {
    case "$FORMAT" in
        deb)
            apt-get update -q &&
                apt-get install -qy --no-install-recommends /packages/*.deb ;;
        rpm)
            case "$ID" in
                rocky | almalinux) dnf install -yq epel-release || return ;;
            esac
            if command -v zypper; then
                zypper -nq install --no-recommends --allow-unsigned-rpm /packages/*.rpm
            else
                dnf install -yq --setopt=install_weak_deps=False /packages/*.rpm
            fi ;;
        arch)
            pacman -Syu --noconfirm &&
                pacman -U --noconfirm /packages/*.pkg.tar.zst ;;
        appimage | tar)
            apt-get update -q &&
                apt-get install -qy --no-install-recommends fish libwayland-client0 \
                    libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon0 libxkbcommon-x11-0 ;;
        *) echo "formato desconocido: $FORMAT"; return 1 ;;
    esac
}
install_package > /tmp/install.log 2>&1 < /dev/null ||
    { tail -n 30 /tmp/install.log; fail "no se pudo instalar"; }

case "$FORMAT" in
    tar)
        tar -xzf /packages/*.tar.gz -C /usr/local --strip-components=1
        bin=/usr/local/bin/termita ;;
    appimage)
        bin=/opt/termita.AppImage
        cp /packages/*.AppImage "$bin"
        chmod +x "$bin"
        export APPIMAGE_EXTRACT_AND_RUN=1 ;; # sin FUSE en el contenedor
esac

[ -x "$bin" ] || fail "falta $bin"
command -v fish > /dev/null || fail "falta fish"
if [ "$FORMAT" != appimage ] && ldd "$bin" | grep 'not found'; then
    fail "faltan bibliotecas"
fi
# Bibliotecas que se cargan con dlopen: se miran antes de instalar Xvfb, que
# trae algunas y ocultaría una dependencia sin declarar.
libs="$(/sbin/ldconfig -p)"
for lib in libwayland-client.so.0 libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 \
    libXi.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0; do
    grep -qF "$lib" <<< "$libs" || fail "falta $lib"
done

# RHEL 10 y derivadas ya no incluyen Xvfb.
case "$ID:$VERSION_ID" in
    rocky:10* | almalinux:10*)
        echo "OK (sin Xvfb: solo instalación y bibliotecas): $PRETTY_NAME, $FORMAT"
        exit 0 ;;
esac

install_xvfb() {
    if command -v apt-get; then apt-get install -qy --no-install-recommends xvfb
    elif command -v pacman; then pacman -S --noconfirm xorg-server-xvfb
    elif command -v zypper; then zypper -nq install --no-recommends xorg-x11-server-Xvfb
    else dnf install -yq xorg-x11-server-Xvfb
    fi
}
install_xvfb > /tmp/xvfb.log 2>&1 < /dev/null ||
    { tail -n 30 /tmp/xvfb.log; fail "no se pudo instalar Xvfb"; }

Xvfb :99 -screen 0 1280x800x24 > /tmp/xvfb-run.log 2>&1 < /dev/null &
for _ in $(seq 20); do [ -S /tmp/.X11-unix/X99 ] && break; sleep 0.5; done
DISPLAY=:99 "$bin" > /tmp/termita.log 2>&1 < /dev/null &
pid=$!

# ¿Hay un proceso `fish`? Por /proc: no todas las imágenes traen pgrep.
fish_running() { grep -qsx fish /proc/[0-9]*/comm; }
for _ in $(seq 40); do fish_running && break; sleep 0.5; done
sleep 2 # que siga viva tras dibujar los primeros frames
if ! fish_running || ! kill -0 "$pid" 2> /dev/null; then
    cat /tmp/termita.log
    fail "Termita no arrancó"
fi
echo "OK: $PRETTY_NAME, $FORMAT"
IN
