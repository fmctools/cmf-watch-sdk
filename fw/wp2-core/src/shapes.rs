//! Anti-aliased Material 3 Expressive geometric shapes (`MaterialShapes`), integer-only for Cortex-M4 (`no_std`).
//!
//! Uses exact Chebyshev polynomials (`cos(2θ)`, `cos(4θ)`, `cos(8θ)`, `cos(12θ)`) from pixel coordinates directly—no
//! trigonometry tables, no floating-point, loop-invariant precomputation outside the pixel loop, and 8-way octant
//! symmetry with an inner/outer fast-path ring so only the ~15% boundary pixels compute exact coverage.

/// Iconic Wear OS 6 / Material 3 Expressive silhouettes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Clean circle.
    Circle,
    /// Expressive superellipse (`L4` squircle with full pillowed corners).
    Squircle,
    /// 4-leaf rounded clover (rotated 45° so lobes fill the corners with soft waists at N/S/E/W).
    Clover4,
    /// 8-lobed scalloped cookie (the Wear OS 6 Play/Pause & active toggle signature).
    Cookie8,
    /// 12-lobed soft starburst / flower (charging & empty-state medallion).
    SoftBurst,
    /// Stadium pill for rectangular or square containers (`radius = min(w, h) / 2`).
    Pill,
}

const Q14: i32 = 16384;

/// Precomputed loop-invariant parameters for a `side x side` square shape so the hot pixel loop does zero setup work.
struct Prepared {
    shape: Shape,
    /// Circle/Pill: r_q4; Polar: r0_q4; Squircle: r_half * 16 + 16
    r0_q4: i32,
    amp_q4: i32,
    r_min2: u32,
    r_max2: u32,
    in4: u64,
    out4: u64,
    lobes: u8,
    sign: i32,
    half_aa: i32,
    scale_aa: i32,
}

impl Prepared {
    fn new(side: i32, shape: Shape) -> Self {
        match shape {
            Shape::Squircle => {
                let r_half = (side - 3).max(1) as u64;
                Self {
                    shape,
                    r0_q4: (r_half as i32) * 16 + 16,
                    amp_q4: 0,
                    r_min2: 0,
                    r_max2: 0,
                    in4: r_half.saturating_sub(2).pow(4),
                    out4: (r_half + 2).pow(4),
                    lobes: 0,
                    sign: 1,
                    half_aa: 16,
                    scale_aa: 0,
                }
            }
            Shape::Circle | Shape::Pill => {
                let r_min = (side - 5).max(0) as u32;
                let r_max = (side - 1).max(0) as u32;
                Self {
                    shape: Shape::Circle,
                    r0_q4: ((side - 3).max(1)) * 16 + 16,
                    amp_q4: 0,
                    r_min2: r_min * r_min,
                    r_max2: r_max * r_max,
                    in4: 0,
                    out4: 0,
                    lobes: 0,
                    sign: 1,
                    half_aa: 16,
                    scale_aa: 0,
                }
            }
            Shape::Clover4 | Shape::Cookie8 | Shape::SoftBurst => {
                let (r0, amp, lobes, sign, half_aa) = match shape {
                    // 4-leaf clover: lobes at 45° corners (sign -1 so cos(4θ) = -1 peaks at diagonals), waists at 0°/90°.
                    Shape::Clover4 => (14746, 2949, 4u8, -1, 20),
                    // 8-lobed scalloped cookie: peaks at 0.965, valleys at 0.775.
                    Shape::Cookie8 => (14254, 1556, 8u8, 1, 22),
                    // 12-lobed soft starburst: peaks at 0.965, valleys at 0.745.
                    _ => (14008, 1802, 12u8, 1, 26),
                };
                let scale = side * 16;
                let r0_q4 = (r0 * scale) >> 14;
                let amp_q4 = (amp * scale) >> 14;
                let r_min = ((r0_q4 - amp_q4 - half_aa).max(0) >> 4) as u32;
                let r_max = (((r0_q4 + amp_q4 + half_aa) >> 4) + 1).max(0) as u32;
                Self {
                    shape,
                    r0_q4,
                    amp_q4,
                    r_min2: r_min * r_min,
                    r_max2: r_max * r_max,
                    in4: 0,
                    out4: 0,
                    lobes,
                    sign,
                    half_aa,
                    scale_aa: (255 << 12) / (half_aa * 2),
                }
            }
        }
    }

    fn alpha(&self, dx: i32, dy: i32) -> u8 {
        match self.shape {
            Shape::Squircle => {
                let (px, py) = (dx.unsigned_abs() as u64, dy.unsigned_abs() as u64);
                let s4 = px * px * px * px + py * py * py * py;
                if s4 <= self.in4 {
                    255
                } else if s4 >= self.out4 {
                    0
                } else {
                    let v = self.r0_q4 - ((s4 << 16).isqrt().isqrt() as i32);
                    if v <= 0 { 0 } else if v >= 32 { 255 } else { ((v * 255) >> 5) as u8 }
                }
            }
            Shape::Circle | Shape::Pill => {
                let r2 = (dx * dx + dy * dy) as u32;
                if r2 <= self.r_min2 {
                    255
                } else if r2 >= self.r_max2 {
                    0
                } else {
                    let v = self.r0_q4 - ((r2 << 8).isqrt() as i32);
                    if v <= 0 { 0 } else if v >= 32 { 255 } else { ((v * 255) >> 5) as u8 }
                }
            }
            Shape::Clover4 | Shape::Cookie8 | Shape::SoftBurst => {
                let r2 = (dx * dx + dy * dy) as u32;
                if r2 <= self.r_min2 {
                    return 255;
                }
                if r2 >= self.r_max2 {
                    return 0;
                }
                // Exact Chebyshev polynomials in Q14 from (dx, dy)
                let c2 = ((dx * dx - dy * dy) * Q14) / (r2 as i32);
                let c4 = ((2 * c2 * c2) >> 14) - Q14;
                let cos_k = match self.lobes {
                    4 => c4,
                    8 => ((2 * c4 * c4) >> 14) - Q14,
                    _ => {
                        let c4_sq = (c4 * c4) >> 14;
                        ((4 * c4 * c4_sq) >> 14) - 3 * c4
                    }
                };
                let target_q4 = self.r0_q4 + ((self.amp_q4 * self.sign * cos_k) >> 14);
                let v = target_q4 - ((r2 << 8).isqrt() as i32) + self.half_aa;
                let span = self.half_aa * 2;
                if v <= 0 { 0 } else if v >= span { 255 } else { ((v * self.scale_aa) >> 12).min(255) as u8 }
            }
        }
    }
}

/// Coverage alpha `0..=255` for a `w x h` stadium pill using precomputed bounds.
#[inline(always)]
fn alpha_pill(dx: i32, dy: i32, hx: i32, hy: i32, r_q4: i32, r_min2: u32, r_max2: u32) -> u8 {
    let qx = (dx.abs() - hx).max(0);
    let qy = (dy.abs() - hy).max(0);
    let r2 = (qx * qx + qy * qy) as u32;
    if r2 <= r_min2 {
        255
    } else if r2 >= r_max2 {
        0
    } else {
        let v = r_q4 - ((r2 << 8).isqrt() as i32);
        if v <= 0 { 0 } else if v >= 32 { 255 } else { ((v * 255) >> 5) as u8 }
    }
}

/// Fills an RGB565+A8 (`LV_IMG_CF_TRUE_COLOR_ALPHA`, 3 bytes/pixel) buffer of `w x h` with a solid anti-aliased
/// `shape` in `color`. For non-square buffers, radial shapes are centered inside the inscribed `min(w, h)` square.
pub fn fill(px: &mut [u8], w: usize, h: usize, shape: Shape, color: u16) {
    if w < 4 || h < 4 || px.len() < w * h * 3 {
        return;
    }
    let [lo, hi] = color.to_le_bytes();
    if w != h {
        let half_x = w.div_ceil(2);
        let half_y = h.div_ceil(2);
        let (wi, hi_i) = (w as i32, h as i32);
        let side = w.min(h) as i32;
        let prep = Prepared::new(side, shape);
        let rad = (side - 3).max(1);
        let (hx, hy) = ((wi - 3 - rad).max(0), (hi_i - 3 - rad).max(0));
        let (r_min, r_max) = ((rad - 2).max(0) as u32, (rad + 2).max(0) as u32);
        let (r_q4, r_min2, r_max2) = (rad * 16 + 16, r_min * r_min, r_max * r_max);
        for y in 0..half_y {
            let dy = 2 * y as i32 + 1 - hi_i;
            let ry = h - 1 - y;
            for x in 0..half_x {
                let dx = 2 * x as i32 + 1 - wi;
                let a = if shape == Shape::Pill {
                    alpha_pill(dx, dy, hx, hy, r_q4, r_min2, r_max2)
                } else if dx.abs() >= side || dy.abs() >= side {
                    0
                } else {
                    prep.alpha(dx, dy)
                };
                let rx = w - 1 - x;
                let pixel = [lo, hi, a];
                for &(py, px_i) in &[(y, x), (y, rx), (ry, x), (ry, rx)] {
                    let off = (py * w + px_i) * 3;
                    if let Some(dst) = px.get_mut(off..off + 3) {
                        dst.copy_from_slice(&pixel);
                    }
                }
            }
        }
        return;
    }
    // Square radial shape: 8-way octant symmetry + hoisted constants
    let side = w;
    let side_i = side as i32;
    let half = side.div_ceil(2);
    let prep = Prepared::new(side_i, shape);
    for y in 0..half {
        let dy = 2 * y as i32 + 1 - side_i;
        let ry = side - 1 - y;
        for x in y..half {
            let dx = 2 * x as i32 + 1 - side_i;
            let a = prep.alpha(dx, dy);
            let rx = side - 1 - x;
            let pixel = [lo, hi, a];
            for &(py, px_i) in &[(y, x), (y, rx), (ry, x), (ry, rx), (x, y), (x, ry), (rx, y), (rx, ry)] {
                let off = (py * side + px_i) * 3;
                if let Some(dst) = px.get_mut(off..off + 3) {
                    dst.copy_from_slice(&pixel);
                }
            }
        }
    }
}

/// Applies an anti-aliased `shape` alpha mask in place to a `side x side` RGB565+A8 picture, leaving RGB untouched.
pub fn mask(px: &mut [u8], side: usize, shape: Shape) {
    if side < 8 || px.len() < side * side * 3 {
        return;
    }
    let side_i = side as i32;
    let half = side.div_ceil(2);
    let prep = Prepared::new(side_i, shape);
    for y in 0..half {
        let dy = 2 * y as i32 + 1 - side_i;
        let ry = side - 1 - y;
        for x in y..half {
            let dx = 2 * x as i32 + 1 - side_i;
            let a = prep.alpha(dx, dy);
            let rx = side - 1 - x;
            for &(py, px_i) in &[(y, x), (y, rx), (ry, x), (ry, rx), (x, y), (x, ry), (rx, y), (rx, ry)] {
                if let Some(slot) = px.get_mut((py * side + px_i) * 3 + 2) {
                    *slot = a;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shapes_are_symmetric_and_stay_inside_box() {
        let side = 96;
        for shape in [Shape::Circle, Shape::Squircle, Shape::Clover4, Shape::Cookie8, Shape::SoftBurst, Shape::Pill] {
            let mut px = vec![0u8; side * side * 3];
            fill(&mut px, side, side, shape, 0xFA23);
            let alpha = |x: usize, y: usize| px[(y * side + x) * 3 + 2];
            assert_eq!(alpha(side / 2, side / 2), 255, "{shape:?} center");
            assert_eq!(alpha(0, 0), 0, "{shape:?} corner");
            for i in 0..side {
                assert_eq!(alpha(i, 0), 0, "{shape:?} top border at {i}");
                assert_eq!(alpha(0, i), 0, "{shape:?} left border at {i}");
            }
            for y in 0..side {
                for x in 0..side {
                    let off = (y * side + x) * 3;
                    assert_eq!([px[off], px[off + 1]], 0xFA23u16.to_le_bytes());
                    assert_eq!(alpha(x, y), alpha(side - 1 - x, y), "{shape:?} flip x");
                    assert_eq!(alpha(x, y), alpha(x, side - 1 - y), "{shape:?} flip y");
                    assert_eq!(alpha(x, y), alpha(y, x), "{shape:?} transpose");
                }
            }
        }
    }

    #[test]
    fn clover_and_cookie_have_distinct_scalloped_silhouettes() {
        let side = 128;
        let mut clover = vec![0u8; side * side * 3];
        fill(&mut clover, side, side, Shape::Clover4, 0xFFFF);
        let a_c = |x: usize, y: usize| clover[(y * side + x) * 3 + 2];
        assert_eq!(a_c(64, 10), 0, "clover should pinch inward at 0°/90°");
        assert_eq!(a_c(25, 25), 255, "clover should bulge out along 45° diagonals");

        let mut cookie = vec![0u8; side * side * 3];
        fill(&mut cookie, side, side, Shape::Cookie8, 0xFFFF);
        let a_k = |x: usize, y: usize| cookie[(y * side + x) * 3 + 2];
        assert!(a_k(64, 5) > 128, "cookie peak at 0° should be opaque");
        assert_eq!(a_k(64 + 22, 64 - 54), 0, "cookie valley at 22.5° should indent");

        let mut burst = vec![0u8; side * side * 3];
        fill(&mut burst, side, side, Shape::SoftBurst, 0xFFFF);
        let a_b = |x: usize, y: usize| burst[(y * side + x) * 3 + 2];
        assert!(a_b(64, 5) > 128, "soft-burst peak at 0° should be opaque");
        assert_eq!(a_b(64 + 14, 64 - 54), 0, "soft-burst valley at 15° should indent");
    }

    #[test]
    fn rectangular_pill_fills_and_is_symmetric() {
        let (w, h) = (160, 68);
        let mut px = vec![0u8; w * h * 3];
        fill(&mut px, w, h, Shape::Pill, 0x1234);
        let a = |x: usize, y: usize| px[(y * w + x) * 3 + 2];
        assert_eq!(a(0, 0), 0);
        assert_eq!(a(w / 2, h / 2), 255);
        assert_eq!(a(w / 2, 4), 255);
        assert_eq!(a(w - 1, h - 1), 0);
    }

    #[test]
    fn mask_preserves_rgb_channels() {
        let side = 96;
        let mut px = vec![0x5Au8; side * side * 3];
        mask(&mut px, side, Shape::Cookie8);
        assert_eq!(px[0], 0x5A);
        assert_eq!(px[1], 0x5A);
        assert_eq!(px[2], 0);
        let mid = ((side / 2) * side + side / 2) * 3;
        assert_eq!(px[mid + 2], 255);
    }
}
