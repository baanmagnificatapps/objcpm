use crate::model::{Kind, valid_name};
use anyhow::{Result, ensure};
use std::{fs, path::Path, process::Command};

const MAIN: &str = r#"#import <Foundation/Foundation.h>
#import <dispatch/dispatch.h>
#include <stdio.h>

int main(void) {
    @autoreleasepool {
        __block NSString *message = nil;
        dispatch_sync(dispatch_get_global_queue(0, 0), ^{
            message = [NSString stringWithFormat:@"hello, %@", @"sam"];
        });
        puts(message.UTF8String);
    }
    return 0;
}
"#;

pub fn init(root: &Path, name: &str, kind: Kind, existing: bool) -> Result<()> {
    ensure!(
        valid_name(name),
        "choose a package name starting with a letter"
    );
    let mut files = vec![];
    let mut manifest = serde_json::json!({"format":1,"name":name,"kind":kind,"dependencies":{}});
    if kind == Kind::App && !existing {
        files.push(("Sources/main.m".into(), MAIN.to_owned()));
        files.push((
            "CMakeLists.txt".into(),
            format!(
                r#"cmake_minimum_required(VERSION 3.25)
project({name} LANGUAGES C OBJC)
include(".objcpm/Packages.cmake")
add_executable({} Sources/main.m)
target_link_libraries({} PRIVATE ObjCPM::Dependencies)
"#,
                name.to_lowercase(),
                name.to_lowercase()
            ),
        ));
    } else if kind == Kind::Library {
        let header = format!("include/{name}/{name}.h");
        let source = format!("Sources/{name}.m");
        manifest["headers"] = serde_json::json!([header]);
        manifest["sources"] = serde_json::json!([source]);
        manifest["version"] = "0.1.0".into();
        manifest["license"] = "UNLICENSED".into();
        files.push((header,format!("#import <Foundation/Foundation.h>\nFOUNDATION_EXPORT NSString *{name}Hello(void);\n")));
        files.push((source,format!("#import <{name}/{name}.h>\nNSString *{name}Hello(void) {{ return @\"hello, sam\"; }}\n")));
        println!("Add a LICENSE file and update the license field before publishing.");
    }
    files.push((
        "objcpm.json".into(),
        serde_json::to_string_pretty(&manifest)? + "\n",
    ));
    if !existing && !root.join(".gitignore").exists() {
        files.push((
            ".gitignore".into(),
            "/.objcpm/\n/.objcpm-previous/\n/.objcpm-stage-*/\n/build/\n".into(),
        ));
    }
    for (file, _) in &files {
        let path = root.join(file);
        ensure!(
            !path.exists() && !path.is_symlink(),
            "{file} already exists"
        );
        for parent in path.ancestors().skip(1).take_while(|p| *p != root) {
            ensure!(
                !parent.is_symlink(),
                "refusing to write through {}",
                parent.display()
            );
        }
    }
    for (file, data) in files {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap())?;
        std::io::Write::write_all(&mut fs::File::create_new(file)?, data.as_bytes())?;
    }
    Ok(())
}

pub fn doctor() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    init(root, "Hello", Kind::App, false)?;
    fs::create_dir(root.join(".objcpm"))?;
    fs::write(
        root.join(".objcpm/Packages.cmake"),
        include_str!("runtime.cmake"),
    )?;
    for args in [
        &["git", "--version"][..],
        &["cmake", "-S", ".", "-B", "build"],
        &["cmake", "--build", "build"],
        &["./build/hello"],
    ] {
        let status = Command::new(args[0])
            .args(&args[1..])
            .current_dir(root)
            .env("CC", "clang")
            .env("OBJC", "clang")
            .status()?;
        ensure!(
            status.success(),
            "toolchain check failed: {}",
            args.join(" ")
        );
    }
    println!("ready: {} {}", std::env::consts::OS, std::env::consts::ARCH);
    Ok(())
}
