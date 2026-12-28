#!/usr/bin/env bash
# Run main last so an incomplete download cannot start an installation.
set -euo pipefail

fail() { printf 'objcpm: %s\n' "$*" >&2; exit 1; }
fetch() {
    curl -q -fsSL --proto '=https' --proto-redir '=https' --retry 2 --max-time 180 \
        --max-filesize 33554432 "$base/$1" -o "$work/$1"
}

verify() {
    cat >"$work/release.pub" <<'KEY'
-----BEGIN PUBLIC KEY-----
MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAvNwg8UZcO/BmoLifKf/4
gBuh94l1HoxgjN0hxF1J17sgRIItnJpbu0m3YS8VGFWh8+N/4kt0BuwN1/cQq6lJ
wFctuUFdStDowk+NrqUVUJF9hAsteUzdFqHld4buLfEOtzBNlMy3ZJIZebhbNOy/
ezEDM83Sduvpf10dF2h/fW8H6/XqzmBIdyH1Y1MpuVT0LeX1R+Ww8Y+RjDCNXiLf
NlYIfcWqujBMs9Egf1a0EIZa4BdUiZr01j+g2kpL5IX+pRycaleXxfNuHMawu2Lw
t31BCksY8PU/dJRjZzOpKERsQDLpTWs6PsY8GBCfGQ3WWWu/A2Adex2vrS9/YiHE
WZ6+Vra4Z0oCq5rNQNpBaJNBuaXxOHAYJ3e2e/dg28wbNqqZlPnL7TeOyxdcfO8I
CsUlK27n20LMkfdSFlHN6JoWrCFtdrvKKILu0df4N++3NLIoXVuUr9iB6MfFY7Bo
+5agVrFXE8wPx3gUQ442/lem8m4eDOVCOaF4VhrGh14fAgMBAAE=
-----END PUBLIC KEY-----
KEY
    fetch SHA256SUMS
    fetch SHA256SUMS.sig
    openssl dgst -sha256 -verify "$work/release.pub" -signature "$work/SHA256SUMS.sig" "$work/SHA256SUMS" ||
        fail 'release signature verification failed'
    local expected actual
    expected=$(awk -v name="$asset" '$2 == name {print $1}' "$work/SHA256SUMS")
    [[ $expected =~ ^[0-9a-f]{64}$ ]] || fail 'missing or ambiguous checksum'
    fetch "$asset"
    actual=$(openssl dgst -sha256 -r "$work/$asset")
    [[ ${actual%% *} == "$expected" ]] || fail 'checksum mismatch'
}

install_mac() {
    local bin="$HOME/.local/bin" pathline profile src
    src="$work/objcpm-$version-macos-universal/objcpm"
    tar -xzf "$work/$asset" -C "$work"
    codesign --verify --strict -R='anchor apple generic and certificate leaf[subject.OU] = "U352XG8SZU" and identifier "com.baanmagnificatapps.objcpm"' "$src"
    [[ $("$src" --version) == "objcpm $version" ]] || fail 'unexpected version'
    mkdir -p "$bin"
    [[ ! -L "$bin/objcpm" && ! -d "$bin/objcpm" ]] || fail "review $bin/objcpm first"
    install -m 755 "$src" "$bin/objcpm"
    if [[ :$PATH: != *":$bin:"* ]]; then
        pathline='export PATH="$HOME/.local/bin:$PATH"'
        local shell=${SHELL:-}
        case ${shell##*/} in
            zsh) profile="${ZDOTDIR:-$HOME}/.zshrc" ;;
            bash) profile="$HOME/.bash_profile"
                for f in .bash_profile .bash_login .profile; do
                    if [[ -f "$HOME/$f" ]]; then profile="$HOME/$f"; break; fi
                done ;;
            *) echo "$pathline"; return ;;
        esac
        if ! grep -Fqx "$pathline" "$profile" 2>/dev/null; then
            printf '\n%s\n' "$pathline" >> "$profile"
        fi
        printf 'open a new terminal or run\n%s\n' "$pathline"
    fi
}

main() {
    version=0.5.1
    if (( $# )); then
        [[ $# == 2 && $1 == --version && $2 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] ||
            fail 'usage: bash install.sh [--version X.Y.Z]'
        version=$2
    fi
    base="https://github.com/baanmagnificatapps/objcpm/releases/download/v$version"
    case $(uname -s) in
        Darwin) asset="objcpm-$version-macos-universal.tar.gz" ;;
        Linux)
            . /etc/os-release
            [[ $ID == ubuntu && $VERSION_ID == 24.04 ]] || fail 'expected ubuntu 24.04'
            arch=$(dpkg --print-architecture)
            [[ $arch == amd64 || $arch == arm64 ]] || fail 'expected amd64 or arm64'
            asset="objcpm_${version}_${arch}.deb" ;;
        *) fail 'expected macos or ubuntu 24.04' ;;
    esac
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    verify
    if [[ $asset == *.deb ]]; then
        local elevate=()
        if (( EUID )); then elevate=(sudo); fi
        "${elevate[@]}" apt-get install -y --no-install-recommends --no-remove "$work/$asset"
        [[ $(/usr/bin/objcpm --version) == "objcpm $version" ]] || fail 'unexpected version'
    else
        install_mac
    fi
    echo "installed objcpm $version"
    echo 'run objcpm doctor to check your build tools'
}

main "$@"
