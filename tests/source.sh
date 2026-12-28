#!/usr/bin/env bash
# Real git histories behind a local test transport. No network or git credentials.
set -euo pipefail
bin=${1:?path to objcpm}
tests=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export OBJCPM_CACHE="$tmp/cache" FIXTURES="$tmp" REAL_GIT="$(command -v git)"
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.org GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.org
mkdir "$tmp/bin" "$tmp/a" "$tmp/b" "$tmp/test app"
cat >"$tmp/bin/git" <<'GIT'
#!/usr/bin/env bash
export GIT_ALLOW_PROTOCOL=file
exec "$REAL_GIT" -c "url.file://$FIXTURES/.insteadOf=https://github.com/example/" "$@"
GIT
chmod +x "$tmp/bin/git"
repo() {
  git init -q -b main
  "$bin" init --library "$1"
  echo 'test fixture only' > LICENSE
  "$bin" check
}
commit() { git add .; git commit -qm fixture; }
fail() { if "$@"; then echo "unexpected success: $*" >&2; exit 1; fi; }
cd "$tmp/a"
repo GreetingKit
echo 'typedef int NoOp;' >> include/GreetingKit/GreetingKit.h
commit
git tag -a v1 -m v1
sha=$(git rev-parse HEAD)
echo '// update' >> Sources/GreetingKit.m
commit
git tag v2
git clone -q --bare . "$tmp/a.git"
export PATH="$tmp/bin:$PATH"
a=github.com/example/a
b=github.com/example/b
cd "$tmp/b"
repo SecondKit
"$bin" add "$a" --tag v1
commit
git tag v1
"$REAL_GIT" clone -q --bare . "$tmp/b.git"
cd "$tmp/test app"
"$bin" init --app Hello
fail "$bin" add "$a" --branch main
fail "$bin" add "$a" --commit "$sha"
fail "$bin" add "$a" --tag v1 --branch main --commit "$sha"
fail "$bin" add "$a" --tag '^1.0'
fail "$bin" add "$a" --branch main --commit 0000000000000000000000000000000000000000
"$bin" add "$a" --branch main --commit "$sha"
"$bin" add "$b" --tag v1
cp objcpm.lock before
fail "$bin" add "$a" --tag v2
cmp before objcpm.lock
"$bin" tree
"$bin" install --locked --offline
cmp before objcpm.lock
echo '#import <GreetingKit/GreetingKit.h>' > Sources/main.m
echo 'int main(void){ @autoreleasepool {return [GreetingKitHello() isEqual:@"hello, sam"] ? 0 : 1;} }' >> Sources/main.m
CC=clang OBJC=clang cmake -S . -B build
cmake --build build
./build/hello
if [[ ${TEST_XCODE:-0} == 1 ]]; then bash "$tests/mac-consumer.sh"; fi
"$bin" remove "$a"
"$bin" tree | grep "$sha"
for f in "$OBJCPM_CACHE"/*/Sources/GreetingKit.m; do echo changed >> "$f"; done
fail "$bin" install --locked --offline
"$bin" remove "$b"
"$bin" install --locked --offline
