# objcpm

objcpm adds objective-c libraries to cmake and xcode projects. it runs on macos and ubuntu. xcode can build the same packages for a mac, an iphone or the ios simulator.

each dependency comes from a public github repository. pick an exact tag or a branch with a full commit id. objcpm never follows the latest commit. there are no version ranges, private repositories or registry accounts.

## install

on macos or ubuntu 24.04, run

```sh
curl -fsSL https://github.com/baanmagnificatapps/objcpm/releases/latest/download/install.sh | bash
```

to install a specific release starting with 0.5.1, run

```sh
curl -fsSL https://github.com/baanmagnificatapps/objcpm/releases/latest/download/install.sh | bash -s -- --version 0.5.1
```

you need curl and openssl. on macos the installer checks the developer id and installs the universal binary in `~/.local/bin`. it adds the directory to your shell profile if needed. on ubuntu the installer chooses arm64 or amd64 and uses apt. install the objective-c tools separately.

the installer trusts the script served by github. it verifies a signed checksum list and the download before installing. to review it first, download [install.sh](install.sh) and read it before running `bash install.sh`. to verify downloads yourself, get [the public key](scripts/release.pub) from a trusted checkout and the checksum files from the same release as the packages.

```sh
openssl dgst -sha256 -verify scripts/release.pub -signature SHA256SUMS.sig SHA256SUMS
openssl dgst -sha256 objcpm-0.5.1-macos-universal.tar.gz
```

look for `Verified OK` and compare the printed digest with the matching line in `SHA256SUMS`. for ubuntu use your deb filename in the second command. to build from a checkout with rust 1.89 or newer, run `cargo install --path . --locked`.

## check your tools

objcpm uses git for source and curl for downloads. for cmake projects, install clang, cmake 3.25 or newer and a build tool such as make.

- on macos, use apple clang and foundation. install xcode for mac and ios app development.
- on ubuntu, use gnustep base built with libobjc2, blocksruntime and libdispatch. the runtime must support arc and blocks. use a compatible `gnustep-config` on your path or the serverkit runtime at `/opt/serverkit/runtime`. the debian package installs the cli. you supply the objective-c runtime.

```sh
objcpm doctor
```

this builds and runs a small foundation app. look for `hello, sam` and a line starting with `ready`. it checks the cmake tools on this computer. it doesn't check your ios signing settings.

## start a new app

```sh
mkdir hello
cd hello
objcpm init --app Hello
objcpm install
CC=clang OBJC=clang cmake -S . -B build
cmake --build build
./build/hello
```

## add a package

these examples use a made-up source repository. replace the repository and revision with yours. a source library needs an `objcpm.json` file at the root of the repository.

pick a tag.

```sh
objcpm add github.com/example/greetingkit --tag v1.0.0
```

or pin one commit on a branch.

```sh
objcpm add github.com/example/greetingkit --branch main \
  --commit 0123456789abcdef0123456789abcdef01234567
```

use a lowercase repository id and all 40 characters of the commit id. the first install checks that the commit is on the branch. to change the pin, run `add` again. to see or remove packages, run

```sh
objcpm tree
objcpm remove github.com/example/greetingkit
```

if two libraries request different commits of the same repository, the install stops and shows both paths. choose compatible pins and try again.

## try a real binary package

agentgraph 0.5.0 ships an apple xcframework and linux sdks. its [recipe](examples/agentgraph.json) lists the filenames, paths and checksums. from your app folder, use the path to your copy of the recipe.

```sh
objcpm add github.com/baanmagnificatapps/agentgraph --tag v0.5.0 \
  --binary "$HOME/objcpm/examples/agentgraph.json"
```

the [release archive](https://github.com/baanmagnificatapps/objcpm/releases/latest) for mac includes `agentgraph.json` next to the program. the ubuntu package installs it in `/usr/share/doc/objcpm/examples/`. objcpm copies the recipe into your manifest. the next developer only needs the manifest and lockfile.

replace `Sources/main.m` in the hello app with

```objc
#import <AgentGraph/AgentGraph.h>
#include <stdio.h>

int main(void) {
    @autoreleasepool {
        AGMemoryStateStore *store = [AGMemoryStateStore new];
        if (!store) return 1;
        puts("agentgraph is ready");
        return 0;
    }
}
```

```sh
cmake --build build
./build/hello
```

binary packages require an exact release tag. objcpm downloads the asset for this computer and checks the sha256 digest. it also verifies the xcframework signature on macos. review the recipe and the package before you run the app. on ubuntu, match the sdk's gnustep version. the agentgraph example was tested with gnustep base 1.32. cmake uses the installed libraries inside `.objcpm/` at run time. bundle those libraries separately if you distribute your app.

## use an existing serverkit or cmake app

run this once at the root of the app. it writes only `objcpm.json`.

```sh
objcpm init --app Shop --existing
objcpm install
```

add a package. in `CMakeLists.txt`, after finding serverkit and creating the app target, add

```cmake
include(".objcpm/Packages.cmake")
target_link_libraries(app PRIVATE ObjCPM::Dependencies)
```

replace `app` with your target name. link your test target the same way if it uses the packages. you can also link one package by name, such as `ObjCPM::AgentGraph`. avoid adding a second copy of a library that serverkit already supplies.

## use xcode on macos or ios

1. run `objcpm init --app Notes --existing` beside the xcode project. add your first package.
2. in xcode, choose file → add package dependencies → add local. press command-shift-g and enter the full path to the app's `.objcpm` directory.
3. add the `ObjCPMDependencies` product to the targets that need it. commit the xcode project. for static libraries with objective-c categories, include `$(inherited) -ObjC` in other linker flags.
4. import the headers in objective-c, for example `#import <AgentGraph/AgentGraph.h>`. select a mac, simulator or device and build.

objcpm generates a local `Package.swift` so xcode can compile the sources and select the right xcframework slice. your app can stay entirely in objective-c. objcpm leaves the xcode project and signing settings alone. before opening a fresh checkout, run `objcpm install --locked`. if you remove the last dependency, detach the local package in xcode.

the generated package starts at macos 13 and ios 15. a dependency can raise either minimum. your app's deployment target must meet the highest requirement. each binary needs a slice for the destination you choose. the ios [notes example](tests/notes.m) uses sqlitekit and databasekit from temporary test repositories. those libraries still live in serverkit.

## share the same build

commit `objcpm.json` and `objcpm.lock`. ignore `.objcpm/`, `.objcpm-previous/`, `.objcpm-stage-*/` and your build folder.

```sh
# on another computer or in ci
objcpm install --locked

# after an install has populated the cache on this computer
objcpm install --locked --offline

# after editing objcpm.json by hand
objcpm install
git diff -- objcpm.json objcpm.lock
```

`--locked` refuses missing or stale locks. a normal install keeps unchanged pins. a cache hit uses the verified contents without contacting github. if a source tag must be fetched again and has moved, installation stops. binary archives are pinned by checksum. set `OBJCPM_CACHE` to change the cache directory from `~/.cache/objcpm`.

## security

review changes to both files before building. a locked install checks consistency with the lock you supply. a cache hit checks the content hash without verifying the remote commit again. an xcframework signature check verifies the signed contents. it accepts ad hoc signatures. review the publisher and recipe separately.

if an interrupted install leaves `.objcpm-previous`, stop and review the files. move that directory outside the project, restore the manifest and lock from a trusted revision and run `objcpm install --locked`. objcpm never restores files from a checkout automatically.

the limits are 1 mib per manifest or recipe, 8 mib per lock, 256 mib per git object store and 1 gib combined for git data, archives and installed package content. git commands have a two-minute timeout. git storage is sampled during fetch, so temporary usage may exceed the limit. see the [security log](security/security_log.md).

## make a source library

```sh
mkdir greetingkit
cd greetingkit
objcpm init --library GreetingKit
```

add a `LICENSE` file and update the license field. list every source file and header you want to ship. a small manifest looks like this.

```json
{
  "format": 1,
  "name": "GreetingKit",
  "kind": "library",
  "version": "0.1.0",
  "license": "MIT",
  "headers": ["include/GreetingKit/GreetingKit.h"],
  "sources": ["Sources/GreetingKit.m"],
  "dependencies": {}
}
```

```sh
objcpm check
objcpm install
```

`check` validates the manifest and local files. test your library in an app before you push it to a public github repository and tag the commit. the git tag selects the release. the version field describes the library.

- put objective-c and c files under `Sources/` and headers under `include/LibraryName/`.
- use `objcpm add` inside the library to declare another package.
- add `"libraries": ["sqlite3"]` for the system sqlite library. on ubuntu, install `libsqlite3-dev` too. sqlite3 is the only extra system library supported in 0.5.0.
- add `"platforms": {"ios": "15.4", "macos": "13.0"}` to declare minimum versions for xcode.

## test and package objcpm

from the objcpm checkout, run

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
bin="$PWD/target/release/objcpm"
bash tests/source.sh "$bin"
bash tests/binary.sh "$bin"
bash scripts/package.sh
```

the source tests create temporary git repositories. the binary tests download agentgraph from github. both suites deliberately test failures. check the exit status. set `SERVERKIT_SDK` to the installed sdk directory to test a serverkit app too.

on a mac with xcode and the ruby `xcodeproj` gem, run

```sh
TEST_XCODE=1 bash tests/source.sh "$bin"
TEST_XCODE=1 bash tests/binary.sh "$bin"
bash tests/ios.sh "$bin" "$HOME/serverkit"
```

the ios test needs a serverkit source checkout. it archives an unsigned device app and creates a temporary iphone 16 simulator. set `IOS_RUNTIME` to an installed simulator runtime identifier if you don't have ios 26.2.

the packaging script builds for the current host and writes to `target/dist/`. these are local builds. the script does not publish, notarize or sign with a distribution identity.

## license

[mit](LICENSE)
