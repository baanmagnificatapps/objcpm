# objcpm

historical design notes. see [the readme](README.md) for the commands and platform support in 0.5.0.

objcpm manages objective-c libraries. a developer should be able to add a library on a mac, commit a manifest and lockfile, and build the same project on ubuntu. the app can use serverkit, but it doesn't have to.

## agreed scope

- keep `objcpm` in its own folder alongside `serverkit` and `AgentGraph`. give it its own repository, tests, release tags and installers when implementation starts.
- accept exactly two ways to request a dependency. give an exact git tag, or give a branch name together with a full commit id. neither form follows new commits automatically.
- support macos and ubuntu first. version ranges can wait.
- prove the design with one small library before extracting databasekit or postgreskit.

the rest of this document describes a proposed design. the repositories under `example` and the commit ids are illustrations.

## what the first demo should look like

imagine a command line app that prints a greeting. its developer runs these commands on a mac.

```sh
mkdir hello
cd hello
objcpm init --app Hello
objcpm add github.com/example/greetingkit --tag v0.1.0
```

`init` creates a small cmake project, a manifest and a main file. `add` reads the library's manifest at the selected commit, shows the source and commit for review, then saves the choice. the developer edits `Sources/main.m`.

```objc
#import <Foundation/Foundation.h>
#import <GreetingKit/GreetingKit.h>
#include <stdio.h>

int main(void) {
    @autoreleasepool {
        NSString *message = GKHello(@"sam");
        puts(message.UTF8String);
    }
    return 0;
}
```

```sh
objcpm install
cmake -S . -B build -DCMAKE_C_COMPILER="$(command -v clang)" -DCMAKE_OBJC_COMPILER="$(command -v clang)"
cmake --build build
./build/hello
```

the app prints `hello, sam`. commit the source, `CMakeLists.txt`, `objcpm.json` and `objcpm.lock`. ignore `.objcpm/` and `build/`.

on a fresh ubuntu machine, install the build tools once. clone the app and run the same build commands, starting with `objcpm install --locked`. the app should print the same line. neither machine needs a copy of the serverkit repository.

## what exists today

| project | what we can reuse | what needs work |
| --- | --- | --- |
| [serverkit 0.7.3](https://github.com/baanmagnificatapps/serverkit/tree/v0.7.3) | cmake targets, a platform runtime target, a project generator and a module list | `serverkit add` only recognizes modules already shipped with the sdk. generated apps already link databasekit |
| [agentgraph 0.5.0](https://github.com/baanmagnificatapps/agentgraph/tree/v0.5.0) | a signed apple archive, linux headers and shared libraries, a pkg-config file and release tests | its cmake project only builds on linux. the apple build uses xcode. importing the existing binaries needs a separate step |
| [postgreskit](https://github.com/baanmagnificatapps/serverkit/tree/v0.7.3/PostgresKit) | pooling, transactions, query deadlines and migration support | it currently links databasekit, serverkitcore and skbridge. identify the smallest reusable pieces before moving it |
| [sqlitekit](https://github.com/baanmagnificatapps/serverkit/tree/v0.7.3/SQLiteKit) | a second databasekit implementation for integration tests | keep agentgraph's existing sqlite store working while testing the new package format |

## first release decisions

| question | proposed answer | reason |
| --- | --- | --- |
| who owns it? | a separate mit-licensed project under `baanmagnificatapps` | apps can use it without installing a web framework |
| what is it written in? | rust is the recommendation, still open for discussion | the cli can run before the objective-c toolchain is installed |
| where do packages live? | public github repositories, one package per repository at first | owners can publish versions without running a registry |
| how do we select source? | an exact tag or a branch plus a full commit | use a release or try a specific change before it ships |
| what do we build? | static objective-c and c libraries from declared files | a common starting point for the two platforms |
| who builds the app? | cmake 3.25 or newer and clang | existing serverkit apps can keep their build commands |
| what waits? | version ranges, private repositories, binary imports, native xcode project integration and ios | each adds separate compatibility or trust decisions |

use json for the first manifest. keep the reader strict enough to catch misspelled keys. if feedback favors toml, decide before promising a stable format.

## should the cli use rust?

**recommendation for discussion** — use rust for the command line tool. keep objective-c for the libraries, example apps and runtime checks.

imagine installing objcpm on a clean ubuntu machine. a prebuilt rust cli can read a manifest, resolve packages and explain which gnustep components are missing before the machine can run a foundation app. users of a prebuilt cli do not need to install rust or cargo. maintainers building the cli from source would need a rust toolchain.

| part | what rust changes |
| --- | --- |
| manifest, dependency graph, git selection, cache and lockfile | one implementation across both systems. no apple foundation or gnustep dependency in the cli |
| checking and building a library | still choose apple clang and foundation on macos, or clang, gnustep and libobjc2 on ubuntu. put those differences in toolchain checks and generated cmake targets |
| shipping objcpm | still build and test binaries for each supported host and architecture. sign the macos download and package the ubuntu build |
| future ios support | the mac runs objcpm. xcode builds the app for a device or simulator. an objective-c app using sqlitekit needs no rust component on the phone |

the trade-off is a second language to maintain. an objective-c cli would share more code and conventions with serverkit, but would need a working gnustep runtime on ubuntu even to diagnose a missing runtime. choose the implementation language before the first engineering milestone.

## platform contract

| | macos | ubuntu |
| --- | --- | --- |
| first test targets | macos 13 or newer, apple silicon and intel | ubuntu 24.04 lts, arm64 and amd64 |
| compiler | apple clang with arc and blocks | clang with arc, blocks and the gnustep 2.0 runtime abi |
| foundation | apple foundation | gnustep base built for libobjc2 |
| additional libraries | system dispatch | compatible libdispatch and blocks runtime |
| first installer | signed and notarized command line archive | signed apt package with compatible runtime dependencies |
| development tools | apple command line tools, cmake and git | clang, cmake, git and the matching gnustep development files |

these are targets for testing. only advertise a combination once it passes. a package can require a newer system. for example, the current agentgraph macos framework requires macos 15.

test the manager and the app toolchain separately. first install the cli on a clean machine. if we choose rust, verify that `objcpm tree` can read a lockfile without gnustep or cargo. then install the platform's objective-c build tools and run the hello app. document any libraries required by the distributed cli itself.

`objcpm doctor` should compile, link and run a tiny foundation program using arc, blocks and dispatch. print the compiler, architecture, runtime paths and the exact failing step. a successful `gnustep-config` lookup alone is insufficient. never replace system libraries or run sudo during a project install.

## two ways to select a dependency

**use an exact tag** when the maintainer has marked the revision you want.

```sh
objcpm add github.com/example/greetingkit --tag v0.1.0
```

**use a branch and commit together** when you want to test a fix that hasn't shipped. the hash below is an example.

```sh
objcpm add github.com/example/greetingkit --branch fix/unicode --commit 8bcaf051f2816c8ad487e191bd259021f20a8c45
```

if the branch has ten more commits tomorrow, your app still builds against the same fix. to move to another commit, run `add` with the new hash. when the fix ships, run `add` again with the release tag. show the old and new selections in the diff.

| request | proposed behavior |
| --- | --- |
| exact tag | look up the literal tag name. follow an annotated tag to its commit. accept lightweight tags too. no github release or version-number format required |
| branch and full commit | on first selection or an explicit change, verify the commit is on that branch or in its history. the commit need not be the branch tip |
| branch alone, commit alone, short hash, mixed forms or missing selector | reject before fetching and show the two valid commands |
| repeated locked install | use the recorded commit and verified source. a branch advancing, being renamed or being deleted must never change the chosen code |
| unavailable pinned source | use a verified cache if available. otherwise fail and identify the missing commit. never substitute the branch tip |
| tag moved since selection | when an online check detects a different target, stop and show both commits. preserve the lockfile. an offline install only checks cached inputs |

apply the same rules to dependencies of dependencies. a tag named `main` and a branch named `main` are distinct. look up the requested kind explicitly.

## the two files a project commits

### objcpm.json

this is the app's request. use a full repository id so that two authors can both publish a library called greetingkit.

```json
{
  "format": 1,
  "name": "Hello",
  "kind": "app",
  "dependencies": {
    "github.com/example/greetingkit": { "tag": "v0.1.0" }
  }
}
```

to try the unreleased fix, replace the dependency entry with the following selection. the rest of the app manifest stays the same.

```json
{
  "github.com/example/greetingkit": {
    "branch": "fix/unicode",
    "commit": "8bcaf051f2816c8ad487e191bd259021f20a8c45"
  }
}
```

a library includes its public headers and implementation files. the compiler should accept the same import on both platforms.

```json
{
  "format": 1,
  "name": "GreetingKit",
  "kind": "library",
  "version": "0.1.0",
  "license": "MIT",
  "sources": ["Sources/GreetingKit.m"],
  "headers": ["include/GreetingKit/GreetingKit.h"],
  "dependencies": {}
}
```

the library’s `version` is descriptive. a development commit may still carry the previous release number. the requested git reference and resolved commit determine what gets built.

the first format accepts relative paths inside the package, public headers under `include/<name>/`, and explicit `.m` and `.c` source lists. validate names before using them in cmake. reject missing files, duplicate target names and paths that escape the package. reserve a separate design for system libraries such as sqlite and libpq. arbitrary compiler flags and install scripts are out of scope.

### objcpm.lock

this is what the project actually uses. the manager writes it in a stable order. the example below abbreviates generated values. real files must contain full identifiers and hashes.

```json
{
  "format": 1,
  "manifestSHA256": "<digest of the normalized app manifest>",
  "packages": [
    {
      "id": "github.com/example/greetingkit",
      "name": "GreetingKit",
      "requested": { "tag": "v0.1.0" },
      "commit": "<full commit id>",
      "sourceSHA256": "<digest of verified source files>",
      "dependencies": []
    }
  ]
}
```

for a branch pin, `requested` contains both `branch` and `commit`. keep each dependency's request on its edge in the graph so two parents can request the same commit in different ways. use one source copy per repository and commit.

keep absolute paths, timestamps, credentials and machine-specific settings out of the lockfile. use one source lockfile across macos and ubuntu. a lockfile pins inputs. builds can still vary with the compiler and system libraries.

## what each command does

| command | behavior |
| --- | --- |
| `objcpm init --app Hello` | create a small app without overwriting existing files |
| `objcpm init --library GreetingKit` | create a header, implementation, manifest and test |
| `objcpm doctor` | check the local toolchain and report missing pieces |
| `objcpm add github.com/example/greetingkit --tag v0.1.0` | resolve the proposed change and show the full dependency diff before saving |
| `objcpm add github.com/example/greetingkit --branch fix/unicode --commit <full-id>` | verify and pin the specified change |
| `objcpm install` | use the existing lock when it matches. create one for a new project. explain stale locks |
| `objcpm install --locked` | fail if the manifest and lock disagree. never rewrite either file |
| `objcpm install --locked --offline` | do the same without network access. list missing cache entries |
| `objcpm tree` | show why each dependency is present, including shared dependencies |
| `objcpm remove github.com/example/greetingkit` | remove a direct dependency. keep it if another library still needs it |
| `objcpm check` | validate a package before publishing, including its files, version and license |

to upgrade one library, run `add` again with its new tag or branch and commit. do not upgrade unrelated packages. failed operations must leave the last working project usable.

## how installation works

1. **read the request.** validate the manifest and lockfile before fetching anything. normalize github owner and repository names for identity. preserve case in objective-c imports.
2. **resolve the request.** for a new selection, resolve the tag or verify the branch and commit. read the manifest at that exact commit. for an existing lock, preserve pins for unchanged dependencies.
3. **resolve the graph.** visit dependencies in stable order. allow a tag and a branch pin for the same repository if both select the same commit. stop on cycles, different commits for one repository or colliding module names. show the paths to the problem.
4. **fetch and verify.** fetch source at the resolved git commit for both forms. verify the commit id and hash the manifest, license, declared headers and sources in sorted path order. define an unambiguous encoding of paths, lengths and raw bytes. exclude archive timestamps and compression. verify this digest on every locked install, including cache hits.
5. **prepare the build.** place verified inputs in a user cache keyed by digest. generate project-local cmake targets under `.objcpm/` in dependency order. an ordinary cmake configure must work offline after installation.
6. **save the result.** stage changes under a project lock. use temporary files and atomic renames. keep a recovery record so an interruption between file replacements can be rolled back on the next run.

for example, if two packages use the same databasekit commit, the build should contain one copy. if they disagree, show a message like this.

```text
could not select one version of databasekit

shop -> postgreskit -> databasekit tag v0.3.0 (commit 12ab34c…)
shop -> sqlitekit   -> databasekit branch fix/rows (commit 98de76f…)

choose versions of postgreskit and sqlitekit that use the same databasekit commit.
no files changed.
```

different versions of an objective-c library can register the same class names in one process. reject known conflicts before linking. package names alone cannot catch every class collision, so include a duplicate-class test in the integration suite.

## how an app links a package

`objcpm install` generates `.objcpm/Packages.cmake`. each package gets a namespaced target. the generated target carries its public include directory, dependencies and platform settings. keep compiler options local to targets.

```cmake
cmake_minimum_required(VERSION 3.25)
project(Hello LANGUAGES C OBJC)
include("${CMAKE_CURRENT_SOURCE_DIR}/.objcpm/Packages.cmake")
add_executable(hello Sources/main.m)
target_link_libraries(hello PRIVATE ObjCPM::GreetingKit)
```

the runtime target should apply arc and blocks to objective-c files, preserve the host app's deployment target and use the correct foundation implementation. test a static library containing only a category. verify the category method works at runtime even when the linker sees no ordinary reference to the object file.

### inside a serverkit project

leave `serverkit add postgres` working as it does now. use `objcpm add` for external packages. in a generated app, put this after the existing line that includes `ServerKitApp.cmake`.

```cmake
include("${CMAKE_CURRENT_SOURCE_DIR}/.objcpm/Packages.cmake")
target_link_libraries(app PRIVATE ObjCPM::GreetingKit)
if(TARGET app-tests)
  target_link_libraries(app-tests PRIVATE ObjCPM::GreetingKit)
endif()
```

run `objcpm install --locked` before `serverkit build` and `serverkit test`. once this works, let the project generator add the integration when a manifest exists. keep `modules.cmake` for sdk modules until each has an explicit migration path.

## publishing a library

1. put `objcpm.json`, source, headers, tests and the license in the repository. run `objcpm check`.
2. build and test on the supported macos and ubuntu machines. test the public headers from a separate consumer project.
3. tag the tested commit, for example `v0.1.0`. use github releases for notes and any optional downloads. source installs should work from the tag alone.
4. test both selectors from an empty cache, then repeat offline. verify that the build still works after moving the checkout.

a branch pin lets another developer try the library before step 3. for long-lived builds, prefer a published tag or retain the verified source. a commit can become unavailable after a branch is deleted or its history is rewritten.

on first install, show the repository, commit and file changes for review. a locally recorded digest detects subsequent changes. it does not prove who authored the code.

## safety and failure cases

- use https and public github repositories first. restrict redirects to expected release download hosts. keep tokens out of logs, lockfiles, errors and generated cmake.
- download and unpack into a temporary directory. reject absolute paths, parent traversal, symlinks, hard links and special files. cap archive size, expanded size, file count and dependency depth.
- generate build instructions from validated data. do not execute a dependency's cmake files, shell hooks or code generators during resolution. treat compiled libraries as trusted application code and review changes before running them.
- verify cached content before reuse. isolate concurrent writers. never fall back to an unverified archive when a download fails.
- print a short actionable message for network failures, github rate limits, missing assets and unsupported platforms. return a nonzero status for automation.
- include the license notices for every resolved library in a form the app can redistribute.

## how agentgraph and the database libraries fit

### first, prove a package can be shared

use greetingkit in a plain command line app and a generated serverkit app. both should build on both systems from one lockfile per app. then add a second fixture that depends on greetingkit to test shared dependencies.

### next, support existing binary releases

keep the existing agentgraph release intact. experiment with a separate, reviewed recipe for its [v0.5.0 downloads](https://github.com/baanmagnificatapps/agentgraph/releases/tag/v0.5.0). later releases can include their own asset metadata.

| target | what the importer should do |
| --- | --- |
| macos | verify the zip and signatures, select the matching macos slice from the xcframework metadata, link apple foundation, and test embedding and signing in a sample app |
| ubuntu | select the matching amd64 or arm64 tarball, verify its checksum, check the gnustep runtime and load the shared libraries from a relocated install |

record every supported asset and digest in the same lockfile. fail clearly if a target is missing. keep the optional openai adapter separate. native xcode support should start with an example app and explicit embedding instructions before attempting to edit a user's project.

### what would xcode and ios support add?

these are separate decisions. an xcode project may target only macos. an ios library can also be added by hand before objcpm understands how to edit a project.

| capability | what the app developer gains | first acceptance test |
| --- | --- | --- |
| xcode integration on macos | install packages from the lockfile, expose their headers and libraries to the app and tests, and build from xcode without copying paths by hand | a fresh checkout builds from xcode and `xcodebuild` after `objcpm install --locked` |
| ios as a target | build source for the iphone or simulator sdk, or choose the correct xcframework slice. check minimum os and system libraries | the same app runs on a simulator and a device, and an archive succeeds |
| deeper automation later | keep target membership, framework embedding and signing settings in sync | repeat an install and remove a package without duplicating entries or losing user settings |

start with generated build settings and a documented one-time setup in xcode. avoid automatic edits to `.pbxproj` until there is a clear need. package install and dependency resolution happen on the mac or in ci.

**first ios trial — sqlitekit in a notes app**

1. declare sqlitekit. let its manifest bring in databasekit once. add support for declaring the system sqlite library and platform-specific requirements.
2. build both libraries against the ios sdk. verify the sqlite apis and databasekit's apple-specific imports on the minimum supported ios version. today's serverkit macos packages are insufficient for this test.
3. create the app's application support directory. use `SQLiteConnection` with `initWithPath:` and a file inside that directory. avoid the server's environment-based default path.
4. create a table, save a note, quit and reopen the app in airplane mode. verify the note is still there. repeat on the device and simulator.

the app uses sqlite on the device. it needs neither a running serverkit server nor a network connection. the benefit is reusing databasekit's query, mapping and migration code. an app that only needs the system sqlite api can already link it directly.

### then, move one database library at a time

1. inventory databasekit's public headers, platform flags and dependencies. teach the package format how to express the required system libraries before extracting it.
2. test databasekit outside serverkit. decide how the sdk will consume that same build. until then, reject a second databasekit in an app that already links the bundled one.
3. identify the libpq loading and connection code postgreskit needs from serverkitcore and skbridge. move just the shared database code into a small dependency if needed. exercise transactions against a real postgres instance.
4. migrate sqlitekit separately. test both drivers in one process with exactly one databasekit. keep the old module commands working during the transition.
5. build an optional agentgraph postgres adapter against the shared packages. test two executors competing for a lease and recovery after a commit. database drivers alone do not implement agentgraph's execution store.

## delivery plan

| milestone | deliverable | done when |
| --- | --- | --- |
| 0 · bootstrap | independent cli, install scripts and `doctor` | clean macos and ubuntu machines can run it without serverkit |
| 1 · local build | parser, local test fixture and generated cmake targets | the greeting app runs on both systems, including a category-only test |
| 2 · git dependencies | exact tags, branch and commit pins, lockfile and cache | an ubuntu build accepts the mac-generated lock. offline replay works. changed bytes, cycles and conflicts fail safely |
| 3 · first public release | installers, documentation and serverkit integration | plain and serverkit apps pass on all advertised architectures. deleting the build folder and reinstalling gives the same dependency graph |
| 4 · binary packages | xcframework and linux shared library imports | an app using the published agentgraph binaries runs on each platform without a source checkout |
| 5 · shared database packages | databasekit first, then drivers and an optional agentgraph adapter | one app uses serverkit and agentgraph with a shared pool and no duplicate classes |

**optional apple milestone** — after the source format and databasekit are stable, try the notes app above. decide whether to ship native xcode integration based on the manual steps that remain. this does not block macos or ubuntu releases.

### first engineering tickets

- [ ] confirm the cli implementation language and create the standalone `objcpm` repository with an mit license.
- [ ] write the format 1 schema and fixtures for valid, malformed, conflicting and cyclic graphs.
- [ ] build `doctor` and test its error message on an incompatible ubuntu runtime.
- [ ] build greetingkit and a category-only fixture locally. keep the fixtures small enough to read in one sitting.
- [ ] generate the cmake include and test it from an app in a path containing spaces.
- [ ] add a clean-machine ci matrix with a plain app and a serverkit app. record compiler and runtime versions in every job.
- [ ] test an exact tag without a release and a branch pin behind the tip. reject a commit from an unrelated branch.
- [ ] test a moved tag, a deleted branch, a missing commit and a changed cache entry. verify that an install never silently changes commits.
- [ ] resolve both forms on macos, install on ubuntu and repeat with networking disabled.
- [ ] interrupt an install midway and verify that the previous lockfile and build still work.

**first decision point:** after milestone 2, use the demo from a fresh checkout on both machines. if it requires hand-editing library paths or installing serverkit, fix that before extracting databasekit.
