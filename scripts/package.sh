#!/usr/bin/env bash
# Build a local archive or Debian package for the current host.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked
target=${CARGO_TARGET_DIR:-target}
bin="$target/release/objcpm"
version=$("$bin" --version | cut -d ' ' -f 2)
out="$target/dist"
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
case $(uname -s) in
  Darwin)
    name="objcpm-$version-macos-$(uname -m)"
    mkdir "$stage/$name"
    install -m 755 "$bin" "$stage/$name/objcpm"
    cp LICENSE README.md examples/agentgraph.json "$stage/$name/"
    COPYFILE_DISABLE=1 tar -czf "$out/$name.tar.gz" -C "$stage" "$name"
    ;;
  Linux)
    chmod 755 "$stage"
    arch=$(dpkg --print-architecture)
    mkdir -p "$stage/DEBIAN" "$stage/usr/bin" "$stage/usr/share/doc/objcpm/examples"
    install -m 755 "$bin" "$stage/usr/bin/objcpm"
    cp LICENSE "$stage/usr/share/doc/objcpm/copyright"
    cp README.md "$stage/usr/share/doc/objcpm/"
    cp examples/agentgraph.json "$stage/usr/share/doc/objcpm/examples/"
    cat >"$stage/DEBIAN/control" <<CONTROL
Package: objcpm
Version: $version
Architecture: $arch
Maintainer: Baan Magnificat Apps LLC
Depends: libc6 (>= 2.39), libgcc-s1, git, curl, ca-certificates
Recommends: clang, cmake (>= 3.25), make
Description: Objective-C package manager for public GitHub packages
CONTROL
    dpkg-deb --build --root-owner-group "$stage" "$out/objcpm_${version}_${arch}.deb"
    ;;
  *) echo "unsupported host" >&2; exit 1 ;;
esac
