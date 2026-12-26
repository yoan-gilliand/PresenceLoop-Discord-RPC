//! PresenceLoop: a small, offline Discord Rich Presence manager for Windows.
//! It talks to the Discord app on this PC. The only internet access is the optional update check.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
#![cfg_attr(not(windows), allow(dead_code))]
mod json;
mod live;
mod model;
#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod rpc;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod ui;
mod update;

fn main() {
    #[cfg(windows)]
    ui::main();
}
