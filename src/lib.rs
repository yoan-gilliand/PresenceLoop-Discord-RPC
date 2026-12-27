//! PresenceLoop's shared core: everything except the windows people see.
//! It talks to the Discord app on this computer. The only internet access is the optional update check and,
//! while the window is open, the optional pictures.
pub mod account;
pub mod json;
pub mod lang;
pub mod live;
pub mod model;
pub mod rpc;
pub mod state;
pub mod update;

#[cfg_attr(windows, path = "pipe_win.rs")]
#[cfg_attr(not(windows), path = "pipe_unix.rs")]
mod pipe;
#[cfg_attr(windows, path = "sys_win.rs")]
#[cfg_attr(not(windows), path = "sys_unix.rs")]
pub mod sys;

/// What the Swift interface calls.
#[cfg(not(windows))]
mod ffi;
