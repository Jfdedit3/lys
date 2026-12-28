#!/bin/bash
# Builds Lys, then its package for Debian and Ubuntu, in `target/`. It works on this version of the system and on the
# later ones, so build it on the oldest one to support.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --locked
out=${CARGO_TARGET_DIR:-target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root
lib=$root/usr/lib/lys
doc=$root/usr/share/doc/lys
chmod 755 "$work"

install -d "$lib/locales" "$doc" "$root/usr/bin" "$root/DEBIAN"
install -m 755 "$out/release/lys" "$lib/"
install -m 644 "$out"/release/{*.pak,icudtl.dat,v8_context_snapshot.bin,vk_swiftshader_icd.json} "$lib/"
install -m 644 "$out"/release/locales/*.pak "$lib/locales/"
install -m 644 "$out"/release/{libcef.so,libvk_swiftshader.so,libvulkan.so.1} "$lib/"
strip --strip-unneeded "$lib"/*.so "$lib/libvulkan.so.1"
# The pages are kept apart from the system with it where the kernel does not let programs do so, as on Ubuntu.
install -m 4755 "$out/release/chrome-sandbox" "$lib/"
ln -s ../lib/lys/lys "$root/usr/bin/lys"
install -Dm 644 lys.desktop -t "$root/usr/share/applications"
install -Dm 644 ../assets/lys.png -t "$root/usr/share/icons/hicolor/512x512/apps"
install -m 644 ../LICENSE "$doc/copyright"
install -m 644 LICENSE.cef "$doc/LICENSE.cef"
install -m 644 assets/icons.LICENSE "$doc/LICENSE.icons"
python3 licenses.py | gzip -9n > "$doc/LICENSES.crates.gz"
gzip -9nc "$out/release/CREDITS.html" > "$doc/CREDITS.chromium.html.gz"

# Finds the packages that hold the libraries.
mkdir "$work/debian"
printf 'Source: lys\n\nPackage: lys\nArchitecture: any\n' > "$work/debian/control"
depends=$(cd "$work" && dpkg-shlibdeps -O -l"$lib" "$lib/lys" "$lib/libcef.so" 2> /dev/null | sed -n 's/^shlibs:Depends=//p')
test -n "$depends"
cat > "$root/DEBIAN/control" <<END
Package: lys
Version: $version
Architecture: $arch
Maintainer: Lys <noreply@github.com>
Homepage: https://github.com/Jfdedit3/lys
Section: web
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $depends, ca-certificates, xdg-utils
Provides: www-browser
Description: Fast web browser with a built-in ad blocker
 Vertical tabs, a session that comes back, and ads and trackers blocked with
 EasyList and EasyPrivacy. No ads of its own and no analytics.
END
dpkg-deb --root-owner-group -Zxz -z1 --build "$root" "$out/lys_${version}_$arch.deb"
