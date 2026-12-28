#!/usr/bin/env bash
# Opt-in network test of an existing public release on the host platform.
set -euo pipefail
bin=${1:?absolute path to objcpm}
recipe="$(cd "$(dirname "$0")/.." && pwd)/examples/agentgraph.json"
tests=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export OBJCPM_CACHE="$tmp/cache"
cd "$tmp"
"$bin" init --app Sample
"$bin" add github.com/baanmagnificatapps/agentgraph --tag v0.5.0 --binary "$recipe"
"$bin" install --locked --offline
cat >Sources/main.m <<'OBJC'
#import <AgentGraph/AgentGraph.h>
int main(void) {
    @autoreleasepool {
        AGMemoryStateStore *store = [AGMemoryStateStore new];
        return store ? 0 : 1;
    }
}
OBJC
CC=clang OBJC=clang cmake -S . -B build
cmake --build build
./build/sample
if [[ ${TEST_XCODE:-0} == 1 ]]; then bash "$tests/mac-consumer.sh"; fi
echo changed >> "$(find cache/assets -type f | head -1)"
if "$bin" install --locked --offline; then exit 1; fi
./build/sample
