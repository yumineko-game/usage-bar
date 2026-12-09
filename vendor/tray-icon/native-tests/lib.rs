//! Test the production Windows converter without upstream GUI example dependencies.
#![cfg(windows)]
#![allow(dead_code)]

#[path = "../src/icon.rs"]
mod icon;
#[path = "../src/platform_impl/windows/util.rs"]
mod util;
#[path = "../src/platform_impl/windows/icon.rs"]
mod windows_icon;
mod platform_impl {
    pub(crate) use crate::windows_icon::WinIcon as PlatformIcon;
}
