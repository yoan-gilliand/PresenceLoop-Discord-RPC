//! PresenceLoop: a small, offline Discord Rich Presence manager for Windows.
//! It opens no network connections. It only talks to the Discord app on this PC.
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

fn main() {
    #[cfg(windows)]
    ui::main();
}
