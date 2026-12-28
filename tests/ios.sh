#!/usr/bin/env bash
# Package local copies of ServerKit modules as test-only repos. Also exercise
# a real signed download, with separate slices for device and simulator.
set -euo pipefail
bin=${1:?absolute path to objcpm}
sdk=${2:?absolute path to ServerKit source}
tests=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
device=""
cleanup() {
  if [[ -n $device ]]; then
    xcrun simctl shutdown "$device" || true
    xcrun simctl delete "$device"
  fi
  rm -rf "$tmp"
}
trap cleanup EXIT
. "$tests/git-fixture.sh"
# Keep real GitHub URLs for the AgentGraph download.
sed -i '' 's/GIT_ALLOW_PROTOCOL=file/GIT_ALLOW_PROTOCOL=file:https/' "$tmp/bin/git"
for name in DatabaseKit SQLiteKit; do
  id=$(echo "$name" | tr '[:upper:]' '[:lower:]')
  mkdir -p "$tmp/$id/include/$name" "$tmp/$id/Sources"
  cd "$tmp/$id"
  cp "$sdk/$name/"*.m Sources/
  cp "$sdk/$name/"*.h "include/$name/"
  cp "$sdk/LICENSE" .
  ruby -rjson -e '
    m = {format: 1, kind: "library", name: ARGV.first, license: "MIT",
         sources: Dir["Sources/*.m"], headers: Dir["include/*/*.h"]}
    if ARGV.first == "SQLiteKit"
      m[:dependencies] = {"github.com/example/databasekit"=>{tag: "v1"}}
      m[:platforms] = {ios: "15.4"}
      m[:libraries] = ["sqlite3"]
    end
    puts JSON.generate(m)' "$name" > objcpm.json
  git init -q -b main
  git add .
  git commit -qm fixture
  git tag v1
  "$REAL_GIT" clone -q --bare . "$tmp/$id.git"
done
mkdir "$tmp/app"
cd "$tmp/app"
"$bin" init --app Notes
"$bin" add github.com/example/sqlitekit --tag v1
"$bin" add github.com/baanmagnificatapps/agentgraph --tag v0.5.0 --binary "$tests/../examples/agentgraph.json"
cp "$tests/notes.m" Sources/main.m
ruby "$tests/xcode-project.rb" ios
xc=(xcodebuild -quiet -scheme Consumer -project Consumer.xcodeproj -derivedDataPath derived)
"${xc[@]}" -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO -archivePath Notes.xcarchive archive
"${xc[@]}" -destination 'generic/platform=iOS Simulator' build
device=$(xcrun simctl create objcpm-notes com.apple.CoreSimulator.SimDeviceType.iPhone-16 "${IOS_RUNTIME:-com.apple.CoreSimulator.SimRuntime.iOS-26-2}")
xcrun simctl boot "$device"
xcrun simctl bootstatus "$device" -b
app=org.example.objcpmtest
xcrun simctl install "$device" derived/Build/Products/Debug-iphonesimulator/Consumer.app
data=$(xcrun simctl get_app_container "$device" "$app" data)
for expected in saved reopened; do
  xcrun simctl launch "$device" "$app"
  for i in {1..30}; do
    [[ $(cat "$data/Library/Application Support/status" 2>/dev/null || true) == "$expected" ]] && break
    sleep 1
  done
  test "$(cat "$data/Library/Application Support/status")" = "$expected"
  echo "note $expected"
  xcrun simctl terminate "$device" "$app"
done
