//! The sender's picture: a copy of the file's, because the program deletes the file soon after.
use super::*;

const PX: i32 = 128;
const MAX: u64 = 8 << 20;

thread_local! { static FACE: Cell<*mut GpBitmap> = const { Cell::new(null_mut()) }; }

pub(super) fn there() -> bool {
    !FACE.get().is_null()
}

pub(super) unsafe fn load(file: &str) {
    let old = FACE.replace(null_mut());
    if !old.is_null() {
        GdipDisposeImage(old as *mut GpImage);
    }
    if file.is_empty() || !std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= MAX) {
        return;
    }
    let mut src: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromFile(wide(file).as_ptr(), &mut src) != 0 || src.is_null() {
        return;
    }
    let (mut w, mut h, mut copy, mut g) = (0u32, 0u32, null_mut(), null_mut());
    GdipGetImageWidth(src as *mut GpImage, &mut w);
    GdipGetImageHeight(src as *mut GpImage, &mut h);
    let side = w.min(h) as f32;
    if side > 0.0 && GdipCreateBitmapFromScan0(PX, PX, 0, 0x000E_200B /* PixelFormat32bppPARGB */, null(), &mut copy) == 0 && GdipGetImageGraphicsContext(copy as *mut GpImage, &mut g) == 0 {
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let (x, y) = ((w as f32 - side) / 2.0, (h as f32 - side) / 2.0); // the middle of a picture that is not square
        GdipDrawImageRectRect(g, src as *mut GpImage, 0.0, 0.0, PX as f32, PX as f32, x, y, side, side, UnitPixel, null(), 0, null_mut());
        GdipDeleteGraphics(g);
        FACE.set(copy);
    } else if !copy.is_null() {
        GdipDisposeImage(copy as *mut GpImage);
    }
    GdipDisposeImage(src as *mut GpImage);
}

pub(super) unsafe fn draw(g: &Canvas, x: i32, y: i32, d: i32) -> bool {
    let mut b = null_mut();
    if !there() || GdipCreateTexture(FACE.get() as *mut GpImage, WrapModeClamp, &mut b) != 0 {
        return false;
    }
    let k = d as f32 / PX as f32;
    GdipScaleTextureTransform(b, k, k, MatrixOrderAppend);
    GdipTranslateTextureTransform(b, x as f32, y as f32, MatrixOrderAppend);
    GdipFillEllipse(g.0, b as *mut GpBrush, x as f32, y as f32, d as f32, d as f32);
    GdipDeleteBrush(b as *mut GpBrush);
    true
}
