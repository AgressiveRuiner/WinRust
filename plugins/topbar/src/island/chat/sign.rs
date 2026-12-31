//! The programs' signs, drawn by hand in a 24-unit square.
use super::*;

pub(super) unsafe fn draw(g: &Canvas, a: App, x: i32, y: i32, d: i32, argb: u32) {
    let k = d as f32 / 24.0;
    let at = |px: f32, py: f32| PointF { X: x as f32 + px * k, Y: y as f32 + py * k };
    let (mut b, mut path) = (null_mut(), null_mut());
    GdipCreateSolidFill(argb, &mut b);
    GdipCreatePath(FillModeAlternate, &mut path);
    match a {
        App::Telegram => {
            // the paper plane, its fold left open
            for part in [&[(5.0, 11.6), (18.6, 6.2), (9.6, 13.4)][..], &[(18.6, 6.2), (16.3, 17.6), (10.9, 13.7)], &[(9.6, 13.4), (11.0, 14.6), (10.2, 17.4)]] {
                let pts: Vec<PointF> = part.iter().map(|p| at(p.0, p.1)).collect();
                GdipAddPathPolygon(path, pts.as_ptr(), pts.len() as i32);
            }
        }
        App::Discord => {
            let body = [(8.6, 7.2), (10.0, 8.0), (14.0, 8.0), (15.4, 7.2), (17.4, 8.2), (19.0, 14.6), (16.0, 16.8), (14.9, 15.3), (9.1, 15.3), (8.0, 16.8), (5.0, 14.6), (6.6, 8.2)].map(|(px, py)| at(px, py));
            GdipAddPathClosedCurve2(path, body.as_ptr(), body.len() as i32, 0.25);
            for ex in [9.7f32, 14.3] {
                let p = at(ex - 1.25, 10.5);
                GdipAddPathEllipse(path, p.X, p.Y, 2.5 * k, 2.8 * k); // alternate fill: the eyes are holes
            }
        }
        App::Claude => {
            let mut pen = null_mut();
            GdipCreatePen1(argb, 1.7 * k, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            for i in 0..10 {
                let (s, c) = (i as f32 * std::f32::consts::TAU / 10.0 + 0.2).sin_cos();
                let long = if i % 2 == 0 { 7.0 } else { 6.0 };
                let (p, q) = (at(12.0 + 1.6 * c, 12.0 + 1.6 * s), at(12.0 + long * c, 12.0 + long * s));
                GdipDrawLine(g.0, pen, p.X, p.Y, q.X, q.Y);
            }
            GdipDeletePen(pen);
        }
    }
    GdipFillPath(g.0, b as *mut GpBrush, path);
    GdipDeletePath(path);
    GdipDeleteBrush(b as *mut GpBrush);
}
