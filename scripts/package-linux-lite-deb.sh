#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 4 ]]; then
  echo "Usage: $0 <binary-path> <version> <amd64|arm64> <output-deb-path>" >&2
  exit 2
fi

BIN_PATH="$1"
VERSION="$2"
DEB_ARCH="$3"
OUT_DEB="$4"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "ERROR: Binary not found: $BIN_PATH" >&2
  exit 1
fi

case "$DEB_ARCH" in
  amd64|arm64) ;;
  *)
    echo "ERROR: Unsupported Debian architecture '$DEB_ARCH' (expected amd64 or arm64)" >&2
    exit 1
    ;;
esac

# Normalize 4-segment X.Y.Z.BBBB into Debian-safe version string
DEB_VER="$(printf '%s' "${VERSION#v}" | tr -cd '0-9A-Za-z.+:~-')"
if [[ -z "$DEB_VER" || ! "$DEB_VER" =~ ^[0-9] ]]; then
  DEB_VER="0.1.9.${DEB_VER:-001}"
fi
PKG_ROOT="$(mktemp -d)"
trap 'rm -rf "$PKG_ROOT"' EXIT
chmod 0755 "$PKG_ROOT"

mkdir -p \
  "$PKG_ROOT/DEBIAN" \
  "$PKG_ROOT/usr" \
  "$PKG_ROOT/usr/bin" \
  "$PKG_ROOT/usr/share" \
  "$PKG_ROOT/usr/share/applications" \
  "$PKG_ROOT/usr/share/icons" \
  "$PKG_ROOT/usr/share/icons/hicolor" \
  "$PKG_ROOT/usr/share/icons/hicolor/128x128" \
  "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps" \
  "$PKG_ROOT/usr/share/icons/hicolor/scalable" \
  "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps"

chmod 0755 \
  "$PKG_ROOT/DEBIAN" \
  "$PKG_ROOT/usr" \
  "$PKG_ROOT/usr/bin" \
  "$PKG_ROOT/usr/share" \
  "$PKG_ROOT/usr/share/applications" \
  "$PKG_ROOT/usr/share/icons" \
  "$PKG_ROOT/usr/share/icons/hicolor" \
  "$PKG_ROOT/usr/share/icons/hicolor/128x128" \
  "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps" \
  "$PKG_ROOT/usr/share/icons/hicolor/scalable" \
  "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps"

install -m 0755 "$BIN_PATH" "$PKG_ROOT/usr/bin/kuku-remote-lite"

cat > "$PKG_ROOT/usr/share/applications/kuku-remote-lite.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=KuKu Remote Lite
Name[zh_CN]=KuKu 远程 Lite
GenericName=Remote Desktop Host & Controller
GenericName[zh_CN]=轻量远程控制与被控端
Comment=CPU-rendered lightweight KuKu Remote desktop client (zero WebKitGTK, glibc 2.28+)
Comment[zh_CN]=免 WebKitGTK 的轻量级远程桌面主控与被控端（兼容统信 UOS 20 / 银河麒麟 V10 SP1）
Exec=/usr/bin/kuku-remote-lite
Icon=kuku-remote-lite
StartupWMClass=kuku-remote-lite
Terminal=false
Categories=Network;RemoteAccess;Utility;
StartupNotify=true
EOF
chmod 0644 "$PKG_ROOT/usr/share/applications/kuku-remote-lite.desktop"

cat > "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps/kuku-remote-lite.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
  <rect width="128" height="128" rx="28" fill="#2563EB"/>
  <path d="M38 30h16v30l28-30h20L70 64l34 34H84L54 66v32H38V30z" fill="#FFFFFF"/>
</svg>
EOF
chmod 0644 "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps/kuku-remote-lite.svg"

python3 - "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps/kuku-remote-lite.png" <<'PY'
import struct, sys, zlib

w = h = 128
rx = 28.0
raw = bytearray()
for y in range(h):
    raw.append(0)
    for x in range(w):
        cx = max(rx - x - 0.5, 0.0, x + 0.5 - (w - rx))
        cy = max(rx - y - 0.5, 0.0, y + 0.5 - (h - rx))
        in_bg = (cx * cx + cy * cy) <= rx * rx
        if not in_bg:
            raw.extend((0, 0, 0, 0))
            continue
        in_stem = 38 <= x < 54 and 30 <= y < 98
        in_top = 30 <= y < 64 and (54 + (64 - y)) - 14 <= x < (54 + (64 - y)) + 8 and x >= 54
        in_bot = 64 <= y < 98 and (54 + (y - 64)) - 14 <= x < (54 + (y - 64)) + 8 and x >= 54
        if in_stem or in_top or in_bot:
            raw.extend((255, 255, 255, 255))
        else:
            raw.extend((37, 99, 235, 255))

def chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
with open(sys.argv[1], "wb") as fh:
    fh.write(png)
PY
chmod 0644 "$PKG_ROOT/usr/share/icons/hicolor/128x128/apps/kuku-remote-lite.png"

INSTALLED_KB="$(du -sk "$PKG_ROOT/usr" | awk '{print $1}')"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: kuku-remote-lite
Version: ${DEB_VER}
Section: net
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: KuKuVM Team <support@kukuvm.com>
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.28), libstdc++6, libx11-6, libx11-xcb1, libxcb1, libxi6, libxcursor1, libxkbcommon0, libxkbcommon-x11-0, libfontconfig1, libxext6, libxfixes3, libxtst6
Recommends: xclip | xsel, libpcsclite1
Homepage: https://remote.kukuvm.com
Description: Lightweight CPU-rendered KuKu Remote desktop host & controller
 Zero WebKitGTK/GTK3 runtime dependency; compatible with UOS 20,
 Kylin V10 SP1, openKylin, Debian 10+, and Ubuntu 20.04+ (glibc >= 2.28).
EOF
chmod 0644 "$PKG_ROOT/DEBIAN/control"

for hook in postinst postrm; do
  cat > "$PKG_ROOT/DEBIAN/$hook" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF
  chmod 0755 "$PKG_ROOT/DEBIAN/$hook"
done

mkdir -p "$(dirname "$OUT_DEB")"
dpkg-deb -Zxz --build --root-owner-group "$PKG_ROOT" "$OUT_DEB"
echo "Built $OUT_DEB ($(du -h "$OUT_DEB" | awk '{print $1}'))"
