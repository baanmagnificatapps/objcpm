#!/usr/bin/env bash
# Build a local archive or Debian package for the current host.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -z ${OBJCPM_BINARY:-} ]]; then cargo build --release --locked; fi
target=${CARGO_TARGET_DIR:-target}
bin="${OBJCPM_BINARY:-$target/release/objcpm}"
version=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
[[ $("$bin" --version) == "objcpm $version" ]] || exit 1
out="$target/dist"
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
case $(uname -s) in
  Darwin)
    arch=$(uname -m)
    case "$(lipo -archs "$bin")" in "arm64 x86_64"|"x86_64 arm64") arch=universal ;; esac
    name="objcpm-$version-macos-$arch"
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
