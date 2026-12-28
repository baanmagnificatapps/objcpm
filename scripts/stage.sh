#!/usr/bin/env bash
# Stage only the signed downloads for the tag workflow. Keep binaries off main.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
cd "target/release-$version"
openssl dgst -sha256 -verify ../../scripts/release.pub -signature SHA256SUMS.sig SHA256SUMS
assets=("objcpm-$version-macos-universal.tar.gz" "objcpm_${version}_arm64.deb" "objcpm_${version}_amd64.deb")
shasum -a 256 install.sh release.pub "${assets[@]}" | cmp - SHA256SUMS
cmp install.sh ../../install.sh
cmp release.pub ../../scripts/release.pub
tree=$(
  for file in SHA256SUMS SHA256SUMS.sig "${assets[@]}"; do
    printf '100644 blob %s\t%s\n' "$(git hash-object -w "$file")" "$file"
  done | git mktree
)
commit=$(git commit-tree "$tree" -m "Signed objcpm $version release downloads")
git push origin "$commit:refs/heads/release-assets/v$version"
