#!/usr/bin/env bash
# Test with the real signed release files. Use a disposable container on Linux.
set -euo pipefail
assets=${1:?absolute path to a signed release directory}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" SHELL=/bin/zsh PATH="$work/bin:$PATH" FIXTURE="$work/files"
mkdir -p "$HOME" "$work/bin" "$FIXTURE"
cp "$assets"/* "$FIXTURE/"
cat >"$work/bin/curl" <<'STUB'
#!/usr/bin/env bash
set -eu
while [[ $1 != https://* ]]; do shift; done
cp "$FIXTURE/${1##*/}" "$3"
STUB
chmod +x "$work/bin/curl"
fail() { if bash install.sh "$@"; then echo "unexpected success"; exit 1; fi; }
fail --version ../invalid
printf x >>"$FIXTURE/SHA256SUMS"
fail
cp "$assets/SHA256SUMS" "$FIXTURE/"
for file in "$FIXTURE"/*.deb "$FIXTURE"/*.tar.gz; do printf x >>"$file"; done
fail
cp "$assets"/* "$FIXTURE/"
bash install.sh
bash install.sh --version "$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)"
if [[ $(uname) == Darwin ]]; then
    test "$(grep -c 'local/bin' "$HOME/.zshrc")" = 1
    "$HOME/.local/bin/objcpm" --version
fi
