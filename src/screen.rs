//! Single-shot capture. Store only a reduced RGB frame until the user decides.
use anyhow::{Result, ensure};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};

pub struct Frame {
    original: (u32, u32),
    preview: RgbImage,
}
impl Frame {
    pub fn take() -> Result<Self> {
        let frame = capture()?;
        let (w, h) = frame.dimensions();
        ensure!(w > 0 && h > 0, "屏幕尺寸无效");
        let preview = if w.max(h) <= 1280 {
            frame
        } else {
            let scale = 1280. / w.max(h) as f32;
            imageops::resize(
                &frame,
                (w as f32 * scale) as u32,
                (h as f32 * scale) as u32,
                imageops::FilterType::Triangle,
            )
        };
        Ok(Self {
            original: (w, h),
            preview,
        })
    }
    /// Keep the target exactly under the preview crosshair, even at screen edges.
    pub fn detail(&self, x: u16, y: u16) -> slint::Image {
        let (cx, cy) = pixel(self.preview.dimensions(), x, y);
        let tile = RgbImage::from_fn(166, 84, |i, j| {
            self.preview
                .get_pixel_checked((cx + i).wrapping_sub(83), (cy + j).wrapping_sub(42))
                .copied()
                .unwrap_or(image::Rgb([224, 225, 238]))
        });
        slint::Image::from_rgb8(slint::SharedPixelBuffer::clone_from_slice(
            tile.as_raw(),
            166,
            84,
        ))
    }
    pub fn jpeg(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![];
        JpegEncoder::new_with_quality(&mut bytes, 79).encode_image(&self.preview)?;
        Ok(bytes)
    }
    pub fn check(&self, next: &Self, point: Option<(u16, u16)>) -> Result<()> {
        ensure!(
            self.original == next.original,
            "屏幕尺寸发生变化，请重新截图"
        );
        let (w, h) = self.preview.dimensions();
        let matches = |x: u32, y: u32| {
            let (a, b) = (self.preview.get_pixel(x, y), next.preview.get_pixel(x, y));
            a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) < 22)
        };
        let mut diff = 0;
        for y in (0..h).step_by(5) {
            for x in (0..w).step_by(5) {
                if !matches(x, y) {
                    diff += 1;
                }
            }
        }
        ensure!(diff * 25 < w * h / 40, "屏幕发生变化，已停止。请重新截图");
        if let Some((x, y)) = point {
            let (x, y) = pixel((w, h), x, y);
            let mut changed = 0;
            for v in y.saturating_sub(18)..(y + 19).min(h) {
                for u in x.saturating_sub(18)..(x + 19).min(w) {
                    if !matches(u, v) {
                        changed += 1;
                    }
                }
            }
            ensure!(changed < 12, "目标附近已发生变化，取消单击");
        }
        Ok(())
    }
}
pub fn pixel((w, h): (u32, u32), x: u16, y: u16) -> (u32, u32) {
    ((w - 1) * u32::from(x) / 1000, (h - 1) * u32::from(y) / 1000)
}
#[cfg(not(target_os = "macos"))]
fn bgra(w: u32, h: u32, bytes: Vec<u8>) -> Result<RgbImage> {
    ensure!(
        bytes.len() == w as usize * h as usize * 4,
        "不支持的屏幕像素格式"
    );
    Ok(image::ImageBuffer::from_fn(w, h, |x, y| {
        let i = ((y * w + x) * 4) as usize;
        image::Rgb([bytes[i + 2], bytes[i + 1], bytes[i]])
    }))
}

#[cfg(target_os = "linux")]
fn capture() -> Result<RgbImage> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder},
    };
    if crate::desktop::wayland() {
        return crate::portal::capture();
    }
    let (conn, n) = x11rb::connect(None)?;
    let root = &conn.setup().roots[n];
    let geo = conn.get_geometry(root.root)?.reply()?;
    ensure!(
        conn.setup().image_byte_order == ImageOrder::LSB_FIRST && matches!(geo.depth, 24 | 32),
        "需要 24/32 位 X11 显示"
    );
    let (w, h) = (geo.width, geo.height);
    // Never silently send a root image spanning multiple physical monitors.
    use x11rb::protocol::randr::ConnectionExt as _;
    {
        let reply = conn.randr_get_monitors(root.root, true)?.reply()?;
        ensure!(reply.monitors.len() <= 1, "屏幕助手当前仅支持单显示器 X11");
    }
    let raw = conn
        .get_image(ImageFormat::Z_PIXMAP, root.root, 0, 0, w, h, u32::MAX)?
        .reply()?;
    bgra(w.into(), h.into(), raw.data)
}

#[cfg(target_os = "macos")]
fn capture() -> Result<RgbImage> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("view.png");
    let result = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-m", "-x", "-t", "png"])
        .arg(&path)
        .status()?;
    ensure!(result.success(), "请检查屏幕录制权限");
    Ok(image::open(&path)?.into_rgb8())
}

#[cfg(windows)]
fn capture() -> Result<RgbImage> {
    use std::ptr::null_mut;
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    // SAFETY: GDI resources are private to this scope. Restore the previous
    // object before GetDIBits and release every acquired handle on all paths.
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        ensure!(
            w > 0 && h > 0 && w as i64 * h as i64 <= 100_000_000,
            "无效的主屏尺寸"
        );
        let src = GetDC(null_mut());
        ensure!(!src.is_null(), "无法访问屏幕");
        let dc = CreateCompatibleDC(src);
        let bmp = CreateCompatibleBitmap(src, w, h);
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        let mut rows = 0;
        if !dc.is_null() && !bmp.is_null() {
            let old = SelectObject(dc, bmp);
            let copied = BitBlt(dc, 0, 0, w, h, src, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            if copied != 0 {
                let mut info = BITMAPINFO::default();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w;
                info.bmiHeader.biHeight = -h;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                rows = GetDIBits(
                    dc,
                    bmp,
                    0,
                    h as u32,
                    bytes.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                );
            }
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(null_mut(), src);
        ensure!(rows == h, "屏幕读取失败");
        bgra(w as u32, h as u32, bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_target() {
        let a = Frame {
            original: (300, 300),
            preview: RgbImage::new(300, 300),
        };
        let mut b = Frame {
            original: a.original,
            preview: a.preview.clone(),
        };
        a.check(&b, Some((500, 500))).unwrap();
        for x in 139..159 {
            b.preview.put_pixel(x, 150, image::Rgb([255; 3]));
        }
        assert!(a.check(&b, Some((500, 500))).is_err());
        assert_eq!(pixel((1920, 1080), 1000, 1000), (1919, 1079));
    }
}
