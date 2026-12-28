#!/usr/bin/env bash
# Run inside the temporary app from source.sh, using an installed ServerKit SDK.
set -euo pipefail
template="$SERVERKIT_SDK/share/serverkit/Template"
cp "$template/CMakeLists.txt" "$template/main.m" .
cp -R "$template/Tests" .
mv Sources/main.m greeting-demo.m
cat >> CMakeLists.txt <<'CMAKE'

include(".objcpm/Packages.cmake")
target_link_libraries(app PRIVATE ObjCPM::Dependencies)
target_link_libraries(app-tests PRIVATE ObjCPM::Dependencies)
CMAKE
cat >Tests/PackageTests.m <<'OBJC'
#import <XCTest/XCTest.h>
#import <GreetingKit/GreetingKit.h>

@interface PackageTests : XCTestCase
@end
@implementation PackageTests
- (void)testPackage {
    XCTAssertEqualObjects(GreetingKitHello(), @"hello, sam");
}
@end
OBJC
CC=clang OBJC=clang cmake -S . -B sdk-build -DCMAKE_PREFIX_PATH="$SERVERKIT_SDK"
cmake --build sdk-build
ctest --test-dir sdk-build --output-on-failure
