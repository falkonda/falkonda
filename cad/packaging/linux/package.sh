#!/bin/bash
# Makes a .deb of the program for this kind of computer: ./packaging/linux/package.sh [finished program [finished cad-exchange]]
# Without a finished program it builds one first. The result lies in dist/ beside the sources.
# cad-exchange opens the files of Fusion 360 and SolidWorks. Compiling it takes about 6 GB of memory.
set -euo pipefail
cd "$(dirname "$0")/../.."
here=packaging/linux
# the name and the version stand in one place each
name=$(sed -n '/^\[workspace.metadata.app\]/,/^\[/s/^name = "\(.*\)"/\1/p' Cargo.toml)
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
arch=$(dpkg --print-architecture)

built() { echo "$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/$1"; }
if [ $# -ge 1 ]; then program=$1; else cargo build --release --locked -p app; program=$(built app); fi
if [ $# -ge 2 ]; then exchange=$2; else cargo build --release --locked -p app-exchange --bin cad-exchange; exchange=$(built cad-exchange); fi
"$program" --version > /dev/null
"$exchange" --version > /dev/null

work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
root=$work/root
install -Dm755 "$program" "$root/usr/bin/$name"
# the names of the functions stay: reports about mistakes need them
strip --strip-debug "$root/usr/bin/$name"
# not among the programs one can type: only the app starts it
install -Dm755 "$exchange" "$root/usr/lib/$name/cad-exchange"
strip --strip-debug "$root/usr/lib/$name/cad-exchange"
install -Dm644 $here/cad-app.desktop "$root/usr/share/applications/$name.desktop"
install -Dm644 $here/cad-app.svg "$root/usr/share/icons/hicolor/scalable/apps/$name.svg"
install -Dm644 $here/cad-app.xml "$root/usr/share/mime/packages/$name.xml"
install -Dm644 docs/LICENCES.md "$root/usr/share/doc/$name/LICENCES.md"
install -Dm644 LICENSE "$root/usr/share/doc/$name/LICENSE"
install -Dm644 kernel/LICENSE-LGPL-2.1.txt "$root/usr/share/doc/$name/LICENSE-LGPL-2.1.txt"
install -Dm644 kernel/OCCT_LGPL_EXCEPTION.txt "$root/usr/share/doc/$name/OCCT_LGPL_EXCEPTION.txt"
install -Dm644 crates/app-exchange/LICENCE-cadmpeg.txt "$root/usr/share/doc/$name/LICENCE-cadmpeg.txt"
install -Dm644 crates/app-exchange/LICENCE-acadrust.txt "$root/usr/share/doc/$name/LICENCE-acadrust.txt"
install -Dm644 crates/app/assets/fonts/LICENCE-ubuntu-fonts.txt "$root/usr/share/doc/$name/LICENCE-ubuntu-fonts.txt"
install -Dm644 crates/app-puck/LICENCE-anvil-3dmouse.txt "$root/usr/share/doc/$name/LICENCE-anvil-3dmouse.txt"
for f in LICENSE NOTICE LICENCES-OTHERS.md; do install -Dm644 renderer/$f "$root/usr/share/doc/$name/renderer/$f"; done
# what the licence of the kernel asks for: its texts, and its source with our changes
[ -e .kernel/NOTICE ] || { echo "run kernel/setup.sh first" >&2; exit 1; }
for f in LICENSE-LGPL-2.1.txt OCCT_LGPL_EXCEPTION.txt NOTICE; do install -Dm644 .kernel/$f "$root/usr/share/doc/$name/kernel/$f"; done
install -Dm644 -t "$root/usr/share/doc/$name/kernel/patches" kernel/patches/*.patch
from=$(sed -nE 's/^occt-[a-z0-9]+ = \{ git = "([^"]+)", rev = "([0-9a-f]{40})" \}$/\1 at revision \2/p' Cargo.toml | sort -u)
[ "$(grep -c . <<<"$from")" = 1 ] || { echo "Cargo.toml must name one source for the kernel" >&2; exit 1; }
cat > "$root/usr/share/doc/$name/kernel/README" <<END
This program contains the kernel OCCT-Rust, which is based on Open CASCADE Technology.
Licence: GNU LGPL 2.1 with the Open CASCADE exception 1.0, both beside this file.

Its source: $from,
with the changes in the folder "patches", put in one after the other (git am --keep-cr).
END
chmod 644 "$root/usr/share/doc/$name/kernel/README"
# the oldest system library this program runs with
glibc=$(objdump -T "$program" "$exchange" | grep -o 'GLIBC_2\.[0-9]*' | sort -uV | tail -n 1 | cut -d_ -f2)
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: $name
Version: $version
Architecture: $arch
Maintainer: nobody <nobody@localhost>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1, libvulkan1, libxkbcommon0, libwayland-client0 | libx11-6
Recommends: mesa-vulkan-drivers | nvidia-driver, xdg-desktop-portal
Section: graphics
Priority: optional
Description: Falkonda CAD
 Design parts from sketches, change every number at any time, and get the
 result ready for a 3D printer, a machine shop or another program.
END
mkdir -p dist
out=dist/${name}_${version}_$arch.deb
# the old package stays whole until the new one is
dpkg-deb --root-owner-group -Zxz --build "$root" "$out.new" > /dev/null
mv "$out.new" "$out"
echo "$out, $(du -h "$out" | cut -f1)"
