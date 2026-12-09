// Copyright 2022-2022 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

// taken from https://github.com/rust-windowing/winit/blob/92fdf5ba85f920262a61cee4590f4a11ad5738d1/src/platform_impl/windows/icon.rs

use std::{fmt, io, path::Path, sync::Arc};

use windows_sys::{
    core::PCWSTR,
    Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE,
    },
};

use crate::icon::*;

use super::util;

impl RgbaIcon {
    fn into_windows_icon(mut self) -> Result<WinIcon, BadIcon> {
        if self.width == 0 || self.height == 0 {
            return Err(BadIcon::OsError(io::ErrorKind::InvalidInput.into()));
        }

        let width = self.width as usize;
        let row_bytes = width * PIXEL_SIZE;
        // CreateIcon preserves row order for this 32-bit BGRA input. Keep both
        // the color data and its word-aligned AND mask in renderer order.
        let mask_stride = ((width + 15) / 16) * 2;
        let mut and_mask = vec![0; mask_stride * self.height as usize];
        let mut bgra = Vec::with_capacity(self.rgba.len());
        for (y, row) in self.rgba.chunks_exact_mut(row_bytes).enumerate() {
            for (x, pixel) in row.chunks_exact_mut(PIXEL_SIZE).enumerate() {
                if pixel[3] == 0 {
                    and_mask[y * mask_stride + x / 8] |= 0x80 >> (x % 8);
                }
                pixel.swap(0, 2);
            }
            bgra.extend_from_slice(row);
        }
        let handle = unsafe {
            CreateIcon(
                std::ptr::null_mut(),
                self.width as i32,
                self.height as i32,
                1,
                (PIXEL_SIZE * 8) as u8,
                and_mask.as_ptr(),
                bgra.as_ptr(),
            )
        };
        if !handle.is_null() {
            Ok(WinIcon::from_handle(handle))
        } else {
            Err(BadIcon::OsError(io::Error::last_os_error()))
        }
    }
}

#[derive(Debug)]
struct RaiiIcon {
    handle: HICON,
}

#[derive(Clone)]
pub(crate) struct WinIcon {
    inner: Arc<RaiiIcon>,
}

unsafe impl Send for WinIcon {}

impl WinIcon {
    pub fn as_raw_handle(&self) -> HICON {
        self.inner.handle
    }

    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Self, BadIcon> {
        let rgba_icon = RgbaIcon::from_rgba(rgba, width, height)?;
        rgba_icon.into_windows_icon()
    }

    pub(crate) fn from_handle(handle: HICON) -> Self {
        Self {
            #[allow(clippy::arc_with_non_send_sync)]
            inner: Arc::new(RaiiIcon { handle }),
        }
    }

    pub(crate) fn from_path<P: AsRef<Path>>(
        path: P,
        size: Option<(u32, u32)>,
    ) -> Result<Self, BadIcon> {
        // width / height of 0 along with LR_DEFAULTSIZE tells windows to load the default icon size
        let (width, height) = size.unwrap_or((0, 0));

        let wide_path = util::encode_wide(path.as_ref());

        let handle = unsafe {
            LoadImageW(
                std::ptr::null_mut(),
                wide_path.as_ptr(),
                IMAGE_ICON,
                width as i32,
                height as i32,
                LR_DEFAULTSIZE | LR_LOADFROMFILE,
            )
        };
        if !handle.is_null() {
            Ok(WinIcon::from_handle(handle as HICON))
        } else {
            Err(BadIcon::OsError(io::Error::last_os_error()))
        }
    }

    fn from_resource_inner_name(name: PCWSTR, size: Option<(u32, u32)>) -> Result<Self, BadIcon> {
        // width / height of 0 along with LR_DEFAULTSIZE tells windows to load the default icon size
        let (width, height) = size.unwrap_or((0, 0));
        let handle = unsafe {
            LoadImageW(
                util::get_instance_handle(),
                name,
                IMAGE_ICON,
                width as i32,
                height as i32,
                LR_DEFAULTSIZE,
            )
        };
        if !handle.is_null() {
            Ok(WinIcon::from_handle(handle as HICON))
        } else {
            Err(BadIcon::OsError(io::Error::last_os_error()))
        }
    }

    pub(crate) fn from_resource(
        resource_id: u16,
        size: Option<(u32, u32)>,
    ) -> Result<Self, BadIcon> {
        Self::from_resource_inner_name(resource_id as PCWSTR, size)
    }

    pub(crate) fn from_resource_name(
        resource_name: &str,
        size: Option<(u32, u32)>,
    ) -> Result<Self, BadIcon> {
        let wide_name = util::encode_wide(resource_name);
        Self::from_resource_inner_name(wide_name.as_ptr(), size)
    }
}

impl Drop for RaiiIcon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.handle) };
    }
}

impl fmt::Debug for WinIcon {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        (*self.inner).fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::{
        Graphics::Gdi::{
            CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel,
            PatBlt, ReleaseDC, SelectObject, BLACKNESS,
        },
        UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL},
    };

    #[test]
    fn native_icon_keeps_top_and_bottom_rows_and_transparency() {
        let mut rgba = vec![0; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let pixel = (y * 32 + x) * 4;
                let color = if y < 16 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                };
                rgba[pixel..pixel + 4].copy_from_slice(&color);
            }
        }
        // An asymmetric transparent patch also catches a flipped AND mask.
        for y in 2..6 {
            for x in 2..6 {
                let pixel = (y * 32 + x) * 4;
                rgba[pixel..pixel + 4].fill(0);
            }
        }
        let icon = WinIcon::from_rgba(rgba, 32, 32).unwrap();
        // SAFETY: all GDI handles are checked, the selected bitmap lives through
        // the draw, and the previous object is restored before resources are freed.
        let (top, bottom, transparent) = unsafe {
            let screen = GetDC(std::ptr::null_mut());
            assert!(!screen.is_null());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 32, 32);
            assert!(!dc.is_null() && !bitmap.is_null());
            let previous = SelectObject(dc, bitmap);
            assert_ne!(PatBlt(dc, 0, 0, 32, 32, BLACKNESS), 0);
            assert_ne!(
                DrawIconEx(
                    dc,
                    0,
                    0,
                    icon.as_raw_handle(),
                    32,
                    32,
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL
                ),
                0
            );
            let pixels = (GetPixel(dc, 8, 8), GetPixel(dc, 8, 24), GetPixel(dc, 3, 3));
            SelectObject(dc, previous);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            pixels
        };
        assert_eq!(top, 0x000000ff, "top row must stay red");
        assert_eq!(bottom, 0x00ff0000, "bottom row must stay blue");
        assert_eq!(
            transparent, 0,
            "transparent top patch must show the background"
        );
    }
}
