#!/usr/bin/env bash
# Builds what goes on the releases page into dist/: a zip of the DLLs with their licences, and
# SHA256SUMS.txt with the checksum of the zip and of every DLL in it.
#   ./make-release.sh v0.1.0-alpha.1
set -euo pipefail
cd "$(dirname "$0")"
version=${1:?"which version?"}
name=larp-phone-mods-$version
# Not larp_rent_businesses.dll: its listings are Rent Mod's, which are not ours to hand out.
dlls=(larp_career_garage larp_walkin_dealers larp_h4x0rsrus larp_homes larp_police_response larp_phone_host)

[ -z "$(git status --porcelain)" ] || { echo "commit everything first" >&2; exit 1; }
./build-local.sh release

rm -rf dist
mkdir -p "dist/$name/licenses"
for dll in "${dlls[@]}"; do
  cp "target/x86_64-pc-windows-msvc/release/$dll.dll" "dist/$name/"
done
cp LICENSE "dist/$name/licenses/LICENSE.txt"
cp THIRD-PARTY.md "dist/$name/licenses/"
cp crates/police-response/LICENSE "dist/$name/licenses/larp_police_response-GPL-3.0.txt"
cd dist
(cd "$name" && sha256sum -- *.dll > SHA256SUMS.txt)
python3 -m zipfile -c "$name.zip" "$name"
{ sha256sum -- "$name.zip"; cat "$name/SHA256SUMS.txt"; } > SHA256SUMS.txt
cat SHA256SUMS.txt
