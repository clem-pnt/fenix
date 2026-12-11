#!/usr/bin/env bash
# Builds fenix-server_<version>_amd64.deb from a release binary.
# usage: package.sh VERSION BIN OUTDIR
set -euo pipefail
VERSION="$1" BIN="$2" OUT="$3"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$HERE/../.."
mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
WORK="$(mktemp -d)"; trap 'rm -rf "$WORK"' EXIT
DEB="$WORK/deb"
install -Dm755 "$BIN" "$DEB/usr/bin/fenix-server"
install -Dm644 "$HERE/fenix-server.service" "$DEB/lib/systemd/system/fenix-server.service"
install -Dm644 "$HERE/nginx.conf" "$DEB/usr/share/doc/fenix-server/examples/nginx.conf"
install -Dm644 "$ROOT/crates/fenix-server/README.md" "$DEB/usr/share/doc/fenix-server/README.md"
for f in LICENSE-MIT LICENSE-APACHE; do
  install -Dm644 "$ROOT/$f" "$DEB/usr/share/doc/fenix-server/$f"
done
mkdir -p "$DEB/DEBIAN"
DEBVER="${VERSION/-/\~}"
cat > "$DEB/DEBIAN/control" <<CTRL
Package: fenix-server
Version: $DEBVER
Architecture: amd64
Maintainer: Fenix contributors <noreply@github.com>
Homepage: https://github.com/clem-pnt/fenix
Section: net
Priority: optional
Depends: libc6, adduser
Recommends: nginx | caddy
Description: Self-hostable Discord-like chat server
 Fenix instance server: accounts like you@your-instance, servers, channels,
 messages, DMs, friends, roles, attachments. Speaks the protocol of the
 Fenix desktop client. Not affiliated with or endorsed by Discord Inc.
CTRL
cat > "$DEB/DEBIAN/postinst" <<'SH'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
  if ! getent passwd fenix >/dev/null; then
    adduser --system --group --home /var/lib/fenix-server --no-create-home fenix >/dev/null
  fi
  install -d -o fenix -g fenix -m 0750 /var/lib/fenix-server
  systemctl daemon-reload >/dev/null 2>&1 || true
  if [ -f /var/lib/fenix-server/fenix.toml ]; then
    systemctl try-restart fenix-server.service >/dev/null 2>&1 || true
  else
    cat <<MSG
Fenix server installed. Create your instance, then start it:
  sudo -u fenix fenix-server init --data /var/lib/fenix-server \\
      --name exemple --public-url https://chat.example.org
  sudo systemctl enable --now fenix-server
Reverse proxy example: /usr/share/doc/fenix-server/examples/nginx.conf
MSG
  fi
fi
SH
cat > "$DEB/DEBIAN/prerm" <<'SH'
#!/bin/sh
set -e
if [ "$1" = remove ]; then
  systemctl stop fenix-server.service >/dev/null 2>&1 || true
  systemctl disable fenix-server.service >/dev/null 2>&1 || true
fi
SH
cat > "$DEB/DEBIAN/postrm" <<'SH'
#!/bin/sh
set -e
systemctl daemon-reload >/dev/null 2>&1 || true
if [ "$1" = purge ]; then
  rm -rf /var/lib/fenix-server
  deluser --system fenix >/dev/null 2>&1 || true
fi
SH
chmod 755 "$DEB/DEBIAN/postinst" "$DEB/DEBIAN/prerm" "$DEB/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$DEB" "$OUT/fenix-server_${DEBVER}_amd64.deb"
