//! Vector icon set drawn from primitives (no font / image assets).
use crate::gfx::*;
use crate::math::*;

/// Draw icon `name` centred at (cx, cy) inside a box of `s` px.
pub fn draw_icon(g: &mut Surface, name: &str, cx: f32, cy: f32, s: f32, c: Argb) {
    let u = s / 24.0; // design grid is 24x24
    let x0 = cx - 12.0 * u;
    let y0 = cy - 12.0 * u;
    let p = |x: f32, y: f32| (x0 + x * u, y0 + y * u);
    let lw = 2.2 * u;
    let line = |g: &mut Surface, a: (f32, f32), b: (f32, f32)| {
        let (ax, ay) = p(a.0, a.1);
        let (bx, by) = p(b.0, b.1);
        g.line(ax, ay, bx, by, lw, c);
    };
    match name {
        "back" => {
            line(g, (15.0, 5.0), (8.0, 12.0));
            line(g, (8.0, 12.0), (15.0, 19.0));
        }
        "chev_right" => {
            line(g, (9.0, 5.0), (16.0, 12.0));
            line(g, (16.0, 12.0), (9.0, 19.0));
        }
        "close" => {
            line(g, (6.0, 6.0), (18.0, 18.0));
            line(g, (18.0, 6.0), (6.0, 18.0));
        }
        "plus" => {
            line(g, (12.0, 5.0), (12.0, 19.0));
            line(g, (5.0, 12.0), (19.0, 12.0));
        }
        "minus" => line(g, (5.0, 12.0), (19.0, 12.0)),
        "check" => {
            line(g, (5.0, 13.0), (10.0, 18.0));
            line(g, (10.0, 18.0), (19.0, 7.0));
        }
        "play" => {
            let pts = [p(8.0, 5.0), p(19.0, 12.0), p(8.0, 19.0)];
            g.polygon(&pts, c);
        }
        "pause" => {
            let (a, b) = p(7.0, 5.0);
            g.rrect(a, b, 4.0 * u, 14.0 * u, 1.2 * u, c);
            let (a, b) = p(13.0, 5.0);
            g.rrect(a, b, 4.0 * u, 14.0 * u, 1.2 * u, c);
        }
        "next" => {
            g.polygon(&[p(5.0, 5.0), p(15.0, 12.0), p(5.0, 19.0)], c);
            let (a, b) = p(16.0, 5.0);
            g.rrect(a, b, 3.0 * u, 14.0 * u, 1.0 * u, c);
        }
        "prev" => {
            g.polygon(&[p(19.0, 5.0), p(9.0, 12.0), p(19.0, 19.0)], c);
            let (a, b) = p(5.0, 5.0);
            g.rrect(a, b, 3.0 * u, 14.0 * u, 1.0 * u, c);
        }
        "home" => {
            g.polygon(&[p(12.0, 3.5), p(21.0, 11.5), p(3.0, 11.5)], c);
            let (a, b) = p(5.5, 11.0);
            g.rrect(a, b, 13.0 * u, 9.5 * u, 1.5 * u, c);
            let (a, b) = p(10.0, 14.5);
            g.rrect(a, b, 4.0 * u, 6.0 * u, 1.0 * u, mix(c, 0xFF00_0000, 0.55));
        }
        "gear" => {
            let (x, y) = p(12.0, 12.0);
            for i in 0..8 {
                let a = i as f32 * PI / 4.0;
                g.line(x + cosf(a) * 6.5 * u, y + sinf(a) * 6.5 * u, x + cosf(a) * 9.8 * u, y + sinf(a) * 9.8 * u, 3.2 * u, c);
            }
            g.circle(x, y, 7.2 * u, c);
            g.circle(x, y, 3.0 * u, mix(c, 0xFF00_0000, 0.6));
        }
        "wifi" => {
            let (x, y) = p(12.0, 18.0);
            g.circle(x, y, 1.8 * u, c);
            for (i, r) in [5.0f32, 9.0, 13.0].iter().enumerate() {
                let _ = i;
                arc(g, x, y, r * u, -2.35, -0.79, lw, c);
            }
        }
        "battery" => {
            let (a, b) = p(3.0, 7.0);
            g.rrect_stroke(a, b, 16.0 * u, 10.0 * u, 2.5 * u, 1.8 * u, c);
            let (a, b) = p(19.5, 10.0);
            g.rrect(a, b, 2.0 * u, 4.0 * u, 1.0 * u, c);
            let (a, b) = p(5.0, 9.0);
            g.rrect(a, b, 12.0 * u, 6.0 * u, 1.2 * u, c);
        }
        "bell" => {
            let (x, y) = p(12.0, 10.0);
            g.circle(x, y, 6.0 * u, c);
            let (a, b) = p(6.0, 10.0);
            g.rrect(a, b, 12.0 * u, 7.0 * u, 1.5 * u, c);
            let (a, b) = p(4.5, 16.0);
            g.rrect(a, b, 15.0 * u, 2.4 * u, 1.2 * u, c);
            let (x, y) = p(12.0, 20.0);
            g.circle(x, y, 2.0 * u, c);
        }
        "search" => {
            let (x, y) = p(10.5, 10.5);
            g.rrect_stroke(x - 6.0 * u, y - 6.0 * u, 12.0 * u, 12.0 * u, 6.0 * u, 2.0 * u, c);
            line(g, (15.0, 15.0), (20.0, 20.0));
        }
        "globe" => {
            let (x, y) = p(12.0, 12.0);
            g.rrect_stroke(x - 9.0 * u, y - 9.0 * u, 18.0 * u, 18.0 * u, 9.0 * u, 1.8 * u, c);
            g.rrect_stroke(x - 4.0 * u, y - 9.0 * u, 8.0 * u, 18.0 * u, 4.0 * u, 1.6 * u, c);
            g.rect_line(x - 9.0 * u, y, x + 9.0 * u, y, 1.6 * u, c);
        }
        "image" => {
            let (a, b) = p(3.0, 5.0);
            g.rrect_stroke(a, b, 18.0 * u, 14.0 * u, 3.0 * u, 1.8 * u, c);
            g.polygon(&[p(5.0, 17.0), p(10.0, 10.0), p(14.0, 15.0), p(16.0, 12.5), p(19.5, 17.0)], c);
            let (x, y) = p(16.5, 8.5);
            g.circle(x, y, 1.7 * u, c);
        }
        "music" => {
            line(g, (9.0, 18.0), (9.0, 5.0));
            line(g, (9.0, 5.0), (19.0, 3.5));
            line(g, (19.0, 3.5), (19.0, 16.0));
            let (x, y) = p(7.0, 18.0);
            g.circle(x, y, 3.0 * u, c);
            let (x, y) = p(17.0, 16.0);
            g.circle(x, y, 3.0 * u, c);
        }
        "video" => {
            let (a, b) = p(3.0, 6.0);
            g.rrect(a, b, 13.0 * u, 12.0 * u, 3.0 * u, c);
            g.polygon(&[p(17.0, 10.0), p(22.0, 6.5), p(22.0, 17.5), p(17.0, 14.0)], c);
        }
        "mic" => {
            g.rrect(x0 + 9.0 * u, y0 + 3.0 * u, 6.0 * u, 11.0 * u, 3.0 * u, c);
            let (ax, ay) = p(5.5, 11.0);
            let (bx, by) = p(5.5, 13.0);
            g.line(ax, ay, bx, by, lw, c);
            let (cx2, cy2) = p(18.5, 11.0);
            let (dx2, dy2) = p(18.5, 13.0);
            g.line(cx2, cy2, dx2, dy2, lw, c);
            line(g, (5.5, 13.0), (8.0, 16.5));
            line(g, (8.0, 16.5), (12.0, 18.0));
            line(g, (12.0, 18.0), (16.0, 16.5));
            line(g, (16.0, 16.5), (18.5, 13.0));
            line(g, (12.0, 18.0), (12.0, 21.0));
            line(g, (8.5, 21.0), (15.5, 21.0));
        }
        "scan" => {
            for (sx, sy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let cx = 12.0 + sx * 9.0;
                let cy = 12.0 + sy * 9.0;
                line(g, (cx, cy), (cx - sx * 4.5, cy));
                line(g, (cx, cy), (cx, cy - sy * 4.5));
            }
            for k in 0..3 {
                line(g, (8.5 + k as f32 * 3.5, 8.0), (8.5 + k as f32 * 3.5, 16.0));
            }
        }
        "grid" => {
            for i in 0..2 {
                for j in 0..2 {
                    let (a, b) = p(4.0 + i as f32 * 9.0, 4.0 + j as f32 * 9.0);
                    g.rrect(a, b, 7.0 * u, 7.0 * u, 2.0 * u, c);
                }
            }
        }
        "sun" => {
            let (x, y) = p(12.0, 12.0);
            g.circle(x, y, 4.5 * u, c);
            for i in 0..8 {
                let a = i as f32 * PI / 4.0;
                g.line(x + cosf(a) * 7.5 * u, y + sinf(a) * 7.5 * u, x + cosf(a) * 10.0 * u, y + sinf(a) * 10.0 * u, 2.0 * u, c);
            }
        }
        "moon" => {
            let (x, y) = p(12.0, 12.0);
            arc(g, x, y, 6.0 * u, 0.7, 5.6, 5.0 * u, c);
        }
        "lock" => {
            let (a, b) = p(5.0, 10.5);
            g.rrect(a, b, 14.0 * u, 10.5 * u, 3.0 * u, c);
            let (a, b) = p(7.5, 3.5);
            g.rrect_stroke(a, b, 9.0 * u, 12.0 * u, 4.5 * u, 2.0 * u, c);
        }
        "volume" => {
            g.polygon(&[p(4.0, 9.0), p(8.0, 9.0), p(13.0, 4.5), p(13.0, 19.5), p(8.0, 15.0), p(4.0, 15.0)], c);
            let (x, y) = p(13.0, 12.0);
            arc(g, x, y, 4.5 * u, -1.0, 1.0, lw, c);
            arc(g, x, y, 8.0 * u, -1.0, 1.0, lw, c);
        }
        "bolt" => g.polygon(&[p(13.0, 2.5), p(5.5, 13.5), p(11.0, 13.5), p(10.0, 21.5), p(18.5, 10.0), p(12.5, 10.0)], c),
        "dot" => {
            let (x, y) = p(12.0, 12.0);
            g.circle(x, y, 4.0 * u, c);
        }
        "flow" => {
            // three cards in a ribbon — the KiteOS app-switcher mark
            let (a, b) = p(2.0, 7.0);
            g.rrect(a, b, 5.0 * u, 10.0 * u, 2.0 * u, mul_alpha(c, 0.6));
            let (a, b) = p(8.0, 5.0);
            g.rrect(a, b, 8.0 * u, 14.0 * u, 2.5 * u, c);
            let (a, b) = p(17.0, 7.0);
            g.rrect(a, b, 5.0 * u, 10.0 * u, 2.0 * u, mul_alpha(c, 0.6));
        }
        "dice" => {
            let (a, b) = p(3.5, 3.5);
            g.rrect(a, b, 17.0 * u, 17.0 * u, 4.0 * u, c);
            let bg = mix(c, 0xFF00_0000, 0.55);
            for (dx, dy) in [(8.0, 8.0), (16.0, 8.0), (12.0, 12.0), (8.0, 16.0), (16.0, 16.0)] {
                let (x, y) = p(dx, dy);
                g.circle(x, y, 1.7 * u, bg);
            }
        }
        "cards" => {
            g.polygon(&[p(4.0, 6.0), p(13.0, 4.0), p(17.0, 19.0), p(8.0, 21.0)], mix(c, 0xFF00_0000, 0.3));
            let (a, b) = p(8.0, 3.0);
            g.rrect(a, b, 12.0 * u, 17.0 * u, 2.5 * u, c);
            let (x, y) = p(14.0, 11.5);
            g.circle(x, y, 2.6 * u, mix(c, 0xFF00_0000, 0.55));
        }
        "chess" => {
            // knight silhouette
            g.polygon(&[p(7.0, 20.0), p(8.5, 13.0), p(6.0, 11.0), p(10.0, 4.0), p(14.0, 3.5), p(18.0, 8.0), p(17.0, 20.0)], c);
            let (x, y) = p(12.5, 8.0);
            g.circle(x, y, 1.2 * u, mix(c, 0xFF00_0000, 0.6));
            let (a, b) = p(5.0, 20.0);
            g.rrect(a, b, 14.0 * u, 2.6 * u, 1.2 * u, c);
        }
        "tiles" => {
            let (a, b) = p(3.0, 3.0);
            g.rrect(a, b, 18.0 * u, 18.0 * u, 4.0 * u, c);
            let bg = mix(c, 0xFF00_0000, 0.5);
            let (a, b) = p(6.0, 6.0);
            g.rrect(a, b, 5.5 * u, 5.5 * u, 1.5 * u, bg);
            let (a, b) = p(12.5, 12.5);
            g.rrect(a, b, 5.5 * u, 5.5 * u, 1.5 * u, bg);
        }
        "refresh" => {
            let (x, y) = p(12.0, 12.0);
            for i in 0..10 {
                let a0 = 0.6 + i as f32 * 0.52;
                g.line(x + cosf(a0) * 7.0 * u, y + sinf(a0) * 7.0 * u, x + cosf(a0 + 0.52) * 7.0 * u, y + sinf(a0 + 0.52) * 7.0 * u, lw, c);
            }
            g.polygon(&[p(17.0, 3.0), p(20.5, 9.0), p(13.0, 8.5)], c);
        }
        "star" => {
            let (cx, cy) = p(12.0, 12.5);
            let mut pts = [(0.0f32, 0.0f32); 10];
            for (i, pt) in pts.iter_mut().enumerate() {
                let a = -PI / 2.0 + i as f32 * PI / 5.0;
                let r = if i % 2 == 0 { 10.0 } else { 4.4 } * u;
                *pt = (cx + cosf(a) * r, cy + sinf(a) * r);
            }
            g.polygon(&pts, c);
        }
        "info" => {
            let (x, y) = p(12.0, 12.0);
            g.circle(x, y, 10.0 * u, c);
            let bg = mix(c, 0xFF00_0000, 0.6);
            let (x, y) = p(12.0, 7.5);
            g.circle(x, y, 1.4 * u, bg);
            let (a, b) = p(10.9, 10.5);
            g.rrect(a, b, 2.2 * u, 7.0 * u, 1.0 * u, bg);
        }
        "kite" => {
            g.polygon(&[p(12.0, 2.0), p(20.0, 10.0), p(12.0, 22.0), p(4.0, 10.0)], c);
            g.line(p(12.0, 2.0).0, p(12.0, 2.0).1, p(12.0, 22.0).0, p(12.0, 22.0).1, 1.4 * u, mix(c, 0xFF00_0000, 0.5));
            g.line(p(4.0, 10.0).0, p(4.0, 10.0).1, p(20.0, 10.0).0, p(20.0, 10.0).1, 1.4 * u, mix(c, 0xFF00_0000, 0.5));
        }
        "keyboard" => {
            let (a, b) = p(2.0, 6.0);
            g.rrect_stroke(a, b, 20.0 * u, 12.0 * u, 3.0 * u, 1.8 * u, c);
            for i in 0..4 {
                let (x, y) = p(6.0 + i as f32 * 4.0, 10.0);
                g.circle(x, y, 1.0 * u, c);
            }
            let (a, b) = p(7.0, 13.5);
            g.rrect(a, b, 10.0 * u, 2.0 * u, 1.0 * u, c);
        }
        "camera" => {
            let (a, b) = p(3.0, 7.0);
            g.rrect(a, b, 18.0 * u, 12.0 * u, 3.0 * u, c);
            let (x, y) = p(12.0, 13.0);
            g.circle(x, y, 3.6 * u, mix(c, 0xFF00_0000, 0.6));
        }
        "folder" => {
            g.polygon(&[p(3.0, 6.5), p(9.5, 6.5), p(11.5, 8.5), p(21.0, 8.5), p(21.0, 19.0), p(3.0, 19.0)], c);
        }
        "file" => {
            let (a, b) = p(5.5, 3.5);
            g.rrect_stroke(a, b, 13.0 * u, 17.0 * u, 2.2 * u, 1.8 * u, c);
            line(g, (9.0, 10.0), (15.0, 10.0));
            line(g, (9.0, 14.0), (15.0, 14.0));
        }
        "trash" => {
            line(g, (4.5, 7.0), (19.5, 7.0));
            line(g, (9.0, 7.0), (9.0, 4.5));
            line(g, (9.0, 4.5), (15.0, 4.5));
            line(g, (15.0, 4.5), (15.0, 7.0));
            let (a, b) = p(6.5, 7.0);
            g.rrect_stroke(a, b, 11.0 * u, 13.0 * u, 2.0 * u, 1.8 * u, c);
            line(g, (10.0, 11.0), (10.0, 17.0));
            line(g, (14.0, 11.0), (14.0, 17.0));
        }
        "download" => {
            line(g, (12.0, 4.0), (12.0, 15.0));
            line(g, (7.0, 10.5), (12.0, 15.5));
            line(g, (12.0, 15.5), (17.0, 10.5));
            line(g, (5.0, 20.0), (19.0, 20.0));
        }
        "upload" => {
            line(g, (12.0, 16.0), (12.0, 5.0));
            line(g, (7.0, 9.5), (12.0, 4.5));
            line(g, (12.0, 4.5), (17.0, 9.5));
            line(g, (5.0, 20.0), (19.0, 20.0));
        }
        "edit" => {
            line(g, (5.0, 19.0), (6.0, 14.5));
            line(g, (6.0, 14.5), (15.5, 5.0));
            line(g, (15.5, 5.0), (19.0, 8.5));
            line(g, (19.0, 8.5), (9.5, 18.0));
            line(g, (9.5, 18.0), (5.0, 19.0));
        }
        "copy" => {
            let (a, b) = p(8.5, 8.5);
            g.rrect_stroke(a, b, 11.0 * u, 11.0 * u, 2.2 * u, 1.8 * u, c);
            line(g, (15.5, 5.5), (6.5, 5.5));
            line(g, (6.5, 5.5), (5.0, 7.0));
            line(g, (5.0, 7.0), (5.0, 15.5));
        }
        "move" => {
            line(g, (4.0, 12.0), (19.0, 12.0));
            line(g, (14.0, 7.0), (19.5, 12.0));
            line(g, (19.5, 12.0), (14.0, 17.0));
        }
        "bag" => {
            let (a, b) = p(4.5, 8.5);
            g.rrect_stroke(a, b, 15.0 * u, 11.5 * u, 3.0 * u, 1.8 * u, c);
            arc(g, p(12.0, 8.5).0, p(12.0, 8.5).1, 3.5 * u, 3.14159, 6.28318, 1.8 * u, c);
        }
        "calc" => {
            let (a, b) = p(5.0, 3.5);
            g.rrect_stroke(a, b, 14.0 * u, 17.0 * u, 3.0 * u, 1.8 * u, c);
            line(g, (8.5, 8.0), (15.5, 8.0));
            for (x, y) in [(9.0, 12.0), (12.0, 12.0), (15.0, 12.0), (9.0, 16.0), (12.0, 16.0), (15.0, 16.0)] {
                let (cx, cy) = p(x, y);
                g.circle(cx, cy, 1.1 * u, c);
            }
        }
        "clock" => {
            let (x, y) = p(12.0, 12.0);
            arc(g, x, y, 8.5 * u, 0.0, 6.28318, 1.8 * u, c);
            line(g, (12.0, 7.0), (12.0, 12.0));
            line(g, (12.0, 12.0), (15.5, 14.0));
        }
        "save" => {
            let (a, b) = p(4.5, 4.5);
            g.rrect_stroke(a, b, 15.0 * u, 15.0 * u, 2.5 * u, 1.8 * u, c);
            let (a, b) = p(8.0, 4.5);
            g.rrect(a, b, 7.0 * u, 4.5 * u, 0.8 * u, c);
            let (a, b) = p(8.0, 13.0);
            g.rrect_stroke(a, b, 8.0 * u, 6.5 * u, 1.2 * u, 1.6 * u, c);
        }
        "list" => {
            for y in [7.0, 12.0, 17.0] {
                line(g, (9.0, y), (20.0, y));
                let (x, yy) = p(5.0, y);
                g.circle(x, yy, 1.2 * u, c);
            }
        }
        "shuffle" => {
            line(g, (4.0, 7.0), (9.0, 7.0));
            line(g, (9.0, 7.0), (15.0, 17.0));
            line(g, (15.0, 17.0), (20.0, 17.0));
            line(g, (4.0, 17.0), (9.0, 17.0));
            line(g, (9.0, 17.0), (15.0, 7.0));
            line(g, (15.0, 7.0), (20.0, 7.0));
            line(g, (17.5, 4.5), (20.0, 7.0));
            line(g, (17.5, 9.5), (20.0, 7.0));
            line(g, (17.5, 14.5), (20.0, 17.0));
            line(g, (17.5, 19.5), (20.0, 17.0));
        }
        "repeat" => {
            line(g, (5.0, 11.0), (5.0, 9.0));
            line(g, (5.0, 9.0), (8.0, 6.0));
            line(g, (8.0, 6.0), (19.0, 6.0));
            line(g, (16.5, 3.5), (19.0, 6.0));
            line(g, (16.5, 8.5), (19.0, 6.0));
            line(g, (19.0, 13.0), (19.0, 15.0));
            line(g, (19.0, 15.0), (16.0, 18.0));
            line(g, (16.0, 18.0), (5.0, 18.0));
            line(g, (7.5, 15.5), (5.0, 18.0));
            line(g, (7.5, 20.5), (5.0, 18.0));
        }
        "more" => {
            for y in [6.0, 12.0, 18.0] {
                let (x, yy) = p(12.0, y);
                g.circle(x, yy, 1.7 * u, c);
            }
        }
        "bookmark" => {
            g.polygon(&[p(6.5, 3.5), p(17.5, 3.5), p(17.5, 20.5), p(12.0, 16.0), p(6.5, 20.5)], c);
        }
        "tabs" => {
            let (a, b) = p(3.5, 6.0);
            g.rrect_stroke(a, b, 13.0 * u, 13.0 * u, 3.0 * u, 1.8 * u, c);
            line(g, (8.0, 3.5), (18.5, 3.5));
            line(g, (18.5, 3.5), (20.5, 5.5));
            line(g, (20.5, 5.5), (20.5, 15.0));
        }
        "forward" => {
            line(g, (9.0, 5.0), (16.0, 12.0));
            line(g, (16.0, 12.0), (9.0, 19.0));
        }
        "up" => {
            line(g, (5.0, 15.0), (12.0, 8.0));
            line(g, (12.0, 8.0), (19.0, 15.0));
        }
        "down" => {
            line(g, (5.0, 9.0), (12.0, 16.0));
            line(g, (12.0, 16.0), (19.0, 9.0));
        }
        "share" => {
            for (x, y) in [(6.0, 12.0), (17.0, 6.0), (17.0, 18.0)] {
                let (cx, cy) = p(x, y);
                g.circle(cx, cy, 2.4 * u, c);
            }
            line(g, (8.0, 11.0), (15.0, 7.0));
            line(g, (8.0, 13.0), (15.0, 17.0));
        }
        "shield" => {
            g.polygon(&[p(12.0, 3.0), p(19.5, 6.0), p(19.0, 13.0), p(12.0, 21.0), p(5.0, 13.0), p(4.5, 6.0)], c);
        }
        "text" => {
            line(g, (5.0, 6.0), (19.0, 6.0));
            line(g, (12.0, 6.0), (12.0, 19.0));
        }
        "pin" => {
            let (x, y) = p(12.0, 9.5);
            arc(g, x, y, 5.5 * u, 0.0, 6.28318, 1.8 * u, c);
            line(g, (7.5, 12.5), (12.0, 20.5));
            line(g, (16.5, 12.5), (12.0, 20.5));
        }
        _ => {
            // unknown icon: rounded square placeholder
            let (a, b) = p(4.0, 4.0);
            g.rrect_stroke(a, b, 16.0 * u, 16.0 * u, 4.0 * u, 1.8 * u, c);
        }
    }
}

fn arc(g: &mut Surface, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32, c: Argb) {
    let steps = 14;
    let mut px = cx + cosf(a0) * r;
    let mut py = cy + sinf(a0) * r;
    for i in 1..=steps {
        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
        let x = cx + cosf(a) * r;
        let y = cy + sinf(a) * r;
        g.line(px, py, x, y, w, c);
        px = x;
        py = y;
    }
}

impl Surface {
    /// Convenience: thin line without caps.
    pub fn rect_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Argb) {
        self.line(x0, y0, x1, y1, w, c);
    }
}
