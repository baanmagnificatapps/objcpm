use crate::{model::*, resolve::Lock};
use anyhow::Result;
use std::{fmt::Write, fs, path::Path};

pub fn generate(
    dir: &Path,
    packages: &[Manifest],
    binaries: &[crate::binary::Recipe],
    lock: &Lock,
) -> Result<()> {
    let mut out = include_str!("runtime.cmake").to_owned();
    for b in binaries {
        let n = &b.name;
        let a = b.asset()?;
        let path = format!("binary/{n}/{}", a.path);
        writeln!(
            out,
            r#"set(sdk "${{CMAKE_CURRENT_LIST_DIR}}/{path}")
add_library(objcpm_pkg_{n} INTERFACE)
add_library(ObjCPM::{n} ALIAS objcpm_pkg_{n})
target_link_libraries(objcpm_pkg_{n} INTERFACE objcpm_runtime)"#
        )?;
        if cfg!(target_os = "macos") {
            let slice = crate::binary::mac_slice(&dir.join(&path))?;
            writeln!(
                out,
                r#"set(fw "${{sdk}}/{}")
target_compile_options(objcpm_pkg_{n} INTERFACE "-F${{fw}}")
target_link_options(objcpm_pkg_{n} INTERFACE "-F${{fw}}" "LINKER:-rpath,${{fw}}")
target_link_libraries(objcpm_pkg_{n} INTERFACE "-framework {n}")"#,
                slice.display()
            )?;
        } else {
            writeln!(
                out,
                r#"target_include_directories(objcpm_pkg_{n} INTERFACE "${{sdk}}/include")
target_link_options(objcpm_pkg_{n} INTERFACE "LINKER:-rpath,${{sdk}}/lib")
target_link_libraries(objcpm_pkg_{n} INTERFACE "${{sdk}}/lib/lib{}.so")"#,
                n.to_lowercase()
            )?;
            if let Some(h) = &a.prefix_header {
                writeln!(
                    out,
                    r#"target_compile_options(objcpm_pkg_{n} INTERFACE "$<$<COMPILE_LANGUAGE:OBJC>:-include;${{sdk}}/include/{h}>")"#
                )?;
            }
        }
    }
    for m in packages {
        let n = &m.name;
        writeln!(
            out,
            "if(TARGET ServerKit::{n})\n  message(FATAL_ERROR \"{n} is already provided by ServerKit\")\nendif()"
        )?;
        writeln!(out, "set(pkg \"${{CMAKE_CURRENT_LIST_DIR}}/packages/{n}\")")?;
        writeln!(out, "add_library(objcpm_pkg_{n} STATIC")?;
        for file in &m.sources {
            writeln!(out, "  \"${{pkg}}/{file}\"")?;
        }
        writeln!(
            out,
            ")\ntarget_include_directories(objcpm_pkg_{n} PUBLIC \"${{pkg}}/include\" PRIVATE \"${{pkg}}/include/{n}\")"
        )?;
        write!(
            out,
            "target_link_libraries(objcpm_pkg_{n} PUBLIC objcpm_runtime"
        )?;
        for id in m.dependencies.keys() {
            write!(out, " ObjCPM::{}", lock.packages[id].name)?;
        }
        for lib in &m.libraries {
            write!(out, " {lib}")?;
        }
        writeln!(out, ")")?;
        writeln!(
            out,
            "add_library(objcpm_link_{n} INTERFACE)
add_library(ObjCPM::{n} ALIAS objcpm_link_{n})
if(APPLE)
  target_link_libraries(objcpm_link_{n} INTERFACE objcpm_pkg_{n})
else()
  target_link_libraries(objcpm_link_{n} INTERFACE \"$<LINK_LIBRARY:WHOLE_ARCHIVE,objcpm_pkg_{n}>\")
endif()"
        )?;
    }
    for id in lock.roots.keys() {
        writeln!(
            out,
            "target_link_libraries(objcpm_deps INTERFACE ObjCPM::{})",
            lock.packages[id].name
        )?;
    }
    fs::write(dir.join("Packages.cmake"), out)?;
    Ok(())
}
