//! Windows providers.
//!
//! Phase 0 uses PowerShell (present on every supported Windows version) to read
//! structured system state, which keeps this dependency-free and easy to test as
//! pure parsers. Moving the hot paths to direct Win32 FFI is a later optimisation;
//! it must not change the DTOs or behaviour.

pub mod elevate;
pub mod env;
pub mod files;
pub mod hello;
pub mod hosts;
pub mod metrics;
pub mod packages;
pub mod ports;
pub mod processes;
pub(crate) mod ps;
pub mod services;
pub mod startup;
pub mod supervisor;
pub mod system;
pub mod temp;
pub mod webview;
pub mod wsl;
