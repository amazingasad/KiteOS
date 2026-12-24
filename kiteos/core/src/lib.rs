//! KiteOS core: everything above the HAL. `no_std` + `alloc`, zero dependencies.
//! The same crate is linked into the bare-metal kernel (ROM) and into the
//! Android KiteRunner native library, so the OS you flash is the OS you emulate.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub const OS_VERSION: &str = "2.1.0";
pub mod anim;
pub mod chess;
pub mod font;
pub mod ttf;
pub mod fs;
pub mod gfx;
pub mod hal;
pub mod icons;
pub mod image;
pub mod input;
pub mod math;
pub mod media;
pub mod net;
pub mod pkg;
pub mod runtime;
pub mod shell;
pub mod script;
pub mod theme;
pub mod ui;
pub mod web;
