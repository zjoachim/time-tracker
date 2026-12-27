//! Procedural Time Tracker clock icon (dark face, light ring and hands).

fn cov(x: f32) -> f32 { x.clamp(0.0, 1.0) }

fn segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy).max(1e-9)).clamp(0.0, 1.0);
    let cx = ax + vx * t;
    let cy = ay + vy * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn render(size: u32) -> Vec<u8> {
    let n = size.max(8) as f32;
    let half = n / 2.0;
    let mut out = vec![0u8; (size * size * 4) as usize];
    // 10:10 classic clock pose (angles in radians, y down; 0 = +x)
    // 10:10：时针指向 10 点（左上），分针指向 2 点（右上）。
    // 注意两者都是“从 12 点顺时针”正角；此前时针用了负号，结果与分针同向重叠。
    let hour_ang = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (10.0 / 12.0);
    let minute_ang = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (2.0 / 12.0);
    let hx = hour_ang.cos() * 0.42;
    let hy = hour_ang.sin() * 0.42;
    let mx = minute_ang.cos() * 0.56;
    let my = minute_ang.sin() * 0.56;
    let face: (f32, f32, f32) = (14.0, 14.0, 21.0);
    let ring: (f32, f32, f32) = (246.0, 246.0, 250.0);
    let hand_w = 0.055;
    let hour_w = 0.072;
    let ring_r = 0.79;
    let ring_w = 0.10;
    let face_r = 0.92;
    for y in 0..size {
        for x in 0..size {
            // normalized coords in [-1,1], pixel centres
            let ux = (x as f32 + 0.5 - half) / half;
            let uy = (y as f32 + 0.5 - half) / half;
            let d = (ux * ux + uy * uy).sqrt();
            let aa = 2.0 / n; // one pixel in normalized units
            let alpha_face = cov((face_r - d) / aa + 0.5);
            if alpha_face <= 0.0 {
                continue;
            }
            let mut r = face.0;
            let mut g = face.1;
            let mut b = face.2;
            // soft inner shade
            let shade = cov((d - 0.20) / 0.72) * 0.18;
            r += shade * 12.0;
            g += shade * 12.0;
            b += shade * 16.0;
            // outer ring
            let ring_d = ((d - ring_r).abs() - ring_w * 0.5).max(0.0);
            let a_ring = cov(1.0 - ring_d / (aa * 0.8)) * 0.96;
            if a_ring > 0.0 {
                r = r * (1.0 - a_ring) + ring.0 * a_ring;
                g = g * (1.0 - a_ring) + ring.1 * a_ring;
                b = b * (1.0 - a_ring) + ring.2 * a_ring;
            }
            // hands (drawn from centre)
            let dh = segment_dist(ux, uy, 0.0, 0.0, hx, hy) - hour_w;
            let dm = segment_dist(ux, uy, 0.0, 0.0, mx, my) - hand_w;
            let dc = d - 0.11;
            let a_hand = cov((-dh.min(dm).min(dc)) / (aa * 0.8) + 0.5);
            if a_hand > 0.0 {
                r = r * (1.0 - a_hand) + ring.0 * a_hand;
                g = g * (1.0 - a_hand) + ring.1 * a_hand;
                b = b * (1.0 - a_hand) + ring.2 * a_hand;
            }
            let i = ((y * size + x) * 4) as usize;
            out[i] = r.round().clamp(0.0, 255.0) as u8;
            out[i + 1] = g.round().clamp(0.0, 255.0) as u8;
            out[i + 2] = b.round().clamp(0.0, 255.0) as u8;
            out[i + 3] = (alpha_face * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// RGBA straight-alpha icon (for winit window icon / taskbar).
pub fn icon_rgba(size: u32) -> Vec<u8> {
    render(size)
}

/// BGRA straight-alpha icon (for shell tray HICON).
pub fn icon_bgra(size: u32) -> Vec<u8> {
    let mut v = render(size);
    let mut i = 0;
    while i + 3 < v.len() {
        v.swap(i, i + 2);
        i += 4;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_shape_and_transparency() {
        let s = 32u32;
        let rgba = icon_rgba(s);
        assert_eq!(rgba.len(), (s * s * 4) as usize);
        // corner fully transparent
        assert_eq!(rgba[3], 0);
        // centre opaque light hand
        let ci = ((16 * s + 16) * 4) as usize;
        assert!(rgba[ci + 3] > 200);
        assert!(rgba[ci] > 120);
        // some transparent + some opaque pixels
        let transparent = rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert!(transparent > 200);
        let alpha_pixels = rgba.chunks_exact(4).filter(|p| p[3] > 200).count();
        assert!(alpha_pixels > 200);
        let bgra = icon_bgra(s);
        assert_eq!(bgra.len(), rgba.len());
        assert_eq!(rgba[ci], bgra[ci + 2]);

        // 两针不能重叠：10 点方向（左上，半径 0.30）应是浅色时针；
        // 若时针误用负号会落到右上并与分针重合，此处会是深色表盘。
        let big = 128u32;
        let big_rgba = icon_rgba(big);
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (10.0 / 12.0); // 10 点方向（左上）
        let px = (0.30 * t.cos() * (big as f32) / 2.0 + big as f32 / 2.0).round() as usize;
        let py = (0.30 * t.sin() * (big as f32) / 2.0 + big as f32 / 2.0).round() as usize;
        let i = (py * big as usize + px) * 4;
        assert!(big_rgba[i + 3] > 200 && big_rgba[i] > 200, "hour hand should be light at 10 o'clock, got {:?}", &big_rgba[i..i + 4]);
    }
}