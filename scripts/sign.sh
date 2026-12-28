#!/usr/bin/env bash
# Run on the signing Mac after building the three platform packages.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
key=${OBJCPM_SIGNING_KEY:-$HOME/.local/share/objcpm/keys/release.pem}
dir="target/release-$version"
mkdir -p "$dir"
cp install.sh scripts/release.pub "target/dist/objcpm-$version-macos-universal.tar.gz" \
   "target/dist/objcpm_${version}_arm64.deb" "target/dist/objcpm_${version}_amd64.deb" "$dir/"
cd "$dir"
shasum -a 256 install.sh release.pub "objcpm-$version-macos-universal.tar.gz" \
  "objcpm_${version}_arm64.deb" "objcpm_${version}_amd64.deb" > SHA256SUMS
openssl dgst -sha256 -sign "$key" -out SHA256SUMS.sig SHA256SUMS
openssl dgst -sha256 -verify release.pub -signature SHA256SUMS.sig SHA256SUMS
