//! PresenceLoop for Windows. The Mac interface is in `mac/`; both share the code in `lib.rs`.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod img;
#[cfg(windows)]
mod ui;

fn main() {
    #[cfg(windows)]
    ui::main();
}
