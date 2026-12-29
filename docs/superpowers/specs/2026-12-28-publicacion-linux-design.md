# Publicación de compilados para Linux

**Objetivo:** que cualquiera pueda instalar Termita sin compilar, y que publicar una versión consista en subir una etiqueta.

## Diseño (aprobado)

- Etiqueta `vX.Y.Z` → `.github/workflows/release.yml` comprueba que coincide con `Cargo.toml`, pasa la CI, compila, empaqueta, prueba la instalación en contenedores y crea la *release* con `SHA256SUMS`. Si algo falla, no se publica nada. A mano (`workflow_dispatch`) hace lo mismo sin publicar.
- Cada PR y cada cambio en `main` → `ci.yml`: formato, clippy y tests.
- Formatos x86_64: `.deb`, `.rpm`, `.pkg.tar.zst`, `.AppImage` y `.tar.gz`.
- Un único binario compilado en AlmaLinux 9 (glibc 2.34): sirve para Debian 12+, Ubuntu 22.04+, Fedora, RHEL 9+ y Arch.
- La lógica vive en `packaging/*.sh`, ejecutable también en local; los workflows solo la llaman.
- Las herramientas externas se descargan con versión y SHA-256 fijos.

## Enfoques

1. **Un binario + `nfpm` (elegido):** una sola configuración genera deb, rpm y Arch.
2. Compilar en cada distribución con sus herramientas nativas: más trabajo y mantenimiento sin ventaja clara.
3. `cargo-deb` + `cargo-generate-rpm` + PKGBUILD: tres configuraciones que mantener sincronizadas.

## Fuera de alcance

- **Flatpak:** el aislamiento impide usar el `fish` y los programas del sistema; lanzarlos con `flatpak-spawn --host` rompe lo que depende de `/proc/<pid>` de la shell (carpeta actual, shell en primer plano). Requiere cambios en `session.rs`.
- ARM, firma GPG y repositorios `apt`/`dnf`.
