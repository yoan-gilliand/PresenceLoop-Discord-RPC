//! Adds the icon, version details and manifest using `windres`, which comes with the GNU toolchain.
use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("app.o");
    let ran = ["x86_64-w64-mingw32-windres", "windres"].iter().any(|tool| {
        Command::new(tool).args(["-I", "res", "-i", "res/app.rc", "-O", "coff", "-o"]).arg(&out).status().map_or(false, |s| s.success())
    });
    assert!(ran, "windres is needed to add the icon and manifest; install MinGW-w64 and try again");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
