# Instalación de Termita en Linux.
#
#   make install                  # en ~/.local (sin sudo)
#   sudo make install PREFIX=/usr/local
#   make uninstall                # mismo PREFIX que al instalar
#
# DESTDIR permite instalar en un directorio de staging (empaquetado).

PREFIX  ?= $(HOME)/.local
DESTDIR ?=
CARGO   ?= cargo

BINDIR     := $(DESTDIR)$(PREFIX)/bin
APPDIR     := $(DESTDIR)$(PREFIX)/share/applications
ICONDIR    := $(DESTDIR)$(PREFIX)/share/icons/hicolor
ICON_SIZES := 16 24 32 48 64 128 256

BIN := target/release/termita

.PHONY: all build install uninstall

all: build

build:
	$(CARGO) build --release --locked

install: build
	install -Dm755 $(BIN) $(BINDIR)/termita
	install -Dm644 assets/termita.desktop $(APPDIR)/termita.desktop
	for size in $(ICON_SIZES); do \
		install -Dm644 assets/termita-$$size.png \
			$(ICONDIR)/$${size}x$${size}/apps/termita.png; \
	done
	install -Dm644 assets/termita.png $(ICONDIR)/512x512/apps/termita.png
	@$(MAKE) --no-print-directory refresh

uninstall:
	rm -f $(BINDIR)/termita $(APPDIR)/termita.desktop
	for size in $(ICON_SIZES) 512; do \
		rm -f $(ICONDIR)/$${size}x$${size}/apps/termita.png; \
	done
	@$(MAKE) --no-print-directory refresh

# Refresca las cachés de menús e iconos (solo al instalar en el sistema real).
.PHONY: refresh
refresh:
ifeq ($(DESTDIR),)
	-command -v update-desktop-database >/dev/null && update-desktop-database -q $(APPDIR)
	-command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf $(ICONDIR)
endif
