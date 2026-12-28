#!/usr/bin/env bash
# Run from a temporary app that has already installed its packages.
set -euo pipefail
ruby "$(dirname "$0")/xcode-project.rb"
xcodebuild -quiet -project Consumer.xcodeproj -scheme Consumer \
  -destination 'platform=macOS' -derivedDataPath derived CODE_SIGNING_ALLOWED=NO build
derived/Build/Products/Debug/Consumer.app/Contents/MacOS/Consumer
