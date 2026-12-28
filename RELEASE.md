## install

on macos or ubuntu 24.04, run

```sh
curl -fsSL https://github.com/baanmagnificatapps/objcpm/releases/download/v0.5.1/install.sh | bash
```

the installer verifies the signed checksums and selects the correct download. the mac executable is signed and notarized for apple silicon and intel. ubuntu packages are available for arm64 and amd64.

## security fixes

- stop if an earlier install left a recovery folder. review it before restoring any files.
- upgrade the zip reader and limit git operations, input sizes and total install size.
- reject duplicate json keys and malformed lock entries. limit tree depth and escape error output.

review both your manifest and lockfile before building. [read the security log](https://github.com/baanmagnificatapps/objcpm/blob/v0.5.1/security/security_log.md) or [check the setup instructions](https://github.com/baanmagnificatapps/objcpm/blob/v0.5.1/README.md).
