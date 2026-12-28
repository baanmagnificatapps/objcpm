#!/usr/bin/env bash
# Real git histories behind a local test transport. No network or git credentials.
set -euo pipefail
bin=${1:?path to objcpm}
tests=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
. "$tests/git-fixture.sh"
mkdir "$tmp/a" "$tmp/b" "$tmp/test app"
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
cat >> include/GreetingKit/GreetingKit.h <<'OBJC'
@interface NSString (Greeting)
- (NSString *)greeting;
@end
OBJC
cat >Sources/Category.m <<'OBJC'
#import <GreetingKit/GreetingKit.h>
@implementation NSString (Greeting)
- (NSString *)greeting { return [@"hello, " stringByAppendingString:self]; }
@end
OBJC
sed 's/"Sources\/GreetingKit.m"/&, "Sources\/Category.m"/' objcpm.json > manifest
mv manifest objcpm.json
commit
git tag -a v1 -m v1
sha=$(git rev-parse HEAD)
echo '// update' >> Sources/GreetingKit.m
commit
git tag v2
git clone -q --bare . "$tmp/a.git"
a=github.com/example/a
b=github.com/example/b
cd "$tmp/b"
repo SecondKit
"$bin" add "$a" --tag v1
commit
git tag v1
sed 's|github.com/example/a|github.com/example/b|' objcpm.json > manifest
mv manifest objcpm.json
commit
git tag cycle
"$REAL_GIT" clone -q --bare . "$tmp/b.git"
mkdir "$tmp/existing"
cd "$tmp/existing"
echo original > CMakeLists.txt
"$bin" init --app Existing --existing
test ! -e Sources && test ! -e .gitignore
grep -qx original CMakeLists.txt
fail "$bin" install --locked
"$bin" install
sed s/Existing/Renamed/ objcpm.json > manifest
mv manifest objcpm.json
fail "$bin" install --locked
"$bin" install --offline
"$bin" install --locked --offline
cd "$tmp/test app"
"$bin" init --app Hello
fail "$bin" add "$b" --tag cycle
fail "$bin" add "$a" --branch main
fail "$bin" add "$a" --commit "$sha"
fail "$bin" add "$a" --tag v1 --branch main --commit "$sha"
fail "$bin" add "$a" --tag '^1.0'
fail "$bin" add "$a" --branch main --commit 0000000000000000000000000000000000000000
"$bin" add "$a" --branch main --commit "$sha"
"$bin" add "$b" --tag v1
cp objcpm.lock before
sed "s/$sha/invalid/g" before >objcpm.lock
fail "$bin" tree
cp before objcpm.lock
sed 's/"packages": {/"packages": {}, "packages": {/' before >objcpm.lock
fail "$bin" tree
cp before objcpm.lock
mkdir .objcpm-previous
touch .objcpm-previous/pending
cp objcpm.lock .objcpm-previous/
sed s/Hello/Alternate/ objcpm.json >.objcpm-previous/objcpm.json
touch .objcpm-previous/.objcpm.absent
fail "$bin" install --locked --offline
fail "$bin" check
grep -q Hello objcpm.json
cmp before objcpm.lock
test -d .objcpm
mv .objcpm-previous "$tmp/review"
fail "$bin" add "$a" --tag v2
cmp before objcpm.lock
"$bin" tree
"$bin" install --locked --offline
cmp before objcpm.lock
echo '#import <GreetingKit/GreetingKit.h>' > Sources/main.m
echo 'int main(void){ @autoreleasepool {return [[@"sam" greeting] isEqual:@"hello, sam"] ? 0 : 1;} }' >> Sources/main.m
CC=clang OBJC=clang cmake -S . -B build
cmake --build build
./build/hello
if [[ ${TEST_XCODE:-0} == 1 ]]; then bash "$tests/mac-consumer.sh"; fi
if [[ -n ${SERVERKIT_SDK:-} ]]; then bash "$tests/serverkit.sh"; fi
"$bin" remove "$a"
"$bin" tree | grep "$sha"
git --git-dir="$tmp/a.git" tag -f v1 v2
fail env OBJCPM_CACHE="$tmp/empty" "$bin" install --locked
for f in "$OBJCPM_CACHE"/*/Sources/GreetingKit.m; do echo changed >> "$f"; done
fail "$bin" install --locked --offline
"$bin" remove "$b"
"$bin" install --locked --offline
