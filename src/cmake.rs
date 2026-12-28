use crate::{model::*, resolve::Lock};
use anyhow::Result;
use std::{fmt::Write, fs, path::Path};

pub fn generate(dir: &Path, packages: &[Manifest], lock: &Lock) -> Result<()> {
    let mut out = include_str!("runtime.cmake").to_owned();
    for m in packages {
        let n = &m.name;
        writeln!(
            out,
            "if(TARGET ServerKit::{n})\n  message(FATAL_ERROR \"{n} is already provided by ServerKit\")\nendif()"
        )?;
        writeln!(out, "set(pkg \"${{CMAKE_CURRENT_LIST_DIR}}/packages/{n}\")")?;
        writeln!(out, "add_library(objcpm_{n} STATIC")?;
        for file in &m.sources {
            writeln!(out, "  \"${{pkg}}/{file}\"")?;
        }
        writeln!(
            out,
            ")\ntarget_include_directories(objcpm_{n} PUBLIC \"${{pkg}}/include\")"
        )?;
        write!(
            out,
            "target_link_libraries(objcpm_{n} PUBLIC objcpm_runtime"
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
  target_link_libraries(objcpm_link_{n} INTERFACE objcpm_{n})
else()
  target_link_libraries(objcpm_link_{n} INTERFACE \"$<LINK_LIBRARY:WHOLE_ARCHIVE,objcpm_{n}>\")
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
