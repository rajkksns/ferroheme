use crate::{FNV_OFFSET, fnv1a_64};

#[inline]
fn clamp_u32_255(v: u32) -> u32 {
    v.min(255)
}

#[inline]
fn clamp_i32_255(v: i32) -> u32 {
    v.clamp(0, 255) as u32
}

/// Advances the 2D toroidal arterial flow & iron oxidation cellular automaton by one tick.
///
/// Each cell in `src` and `dst` is 4 bytes: `[heme, oxygen, iron, rust]`.
/// Pure integer arithmetic guarantees bit-exact parity across x86_64 and wasm32.
pub fn hemocorrode_step(src: &[u8], dst: &mut [u8], width: u32, height: u32, tick: u32) -> u64 {
    if width == 0 || height == 0 {
        return FNV_OFFSET;
    }
    let w = width as usize;
    let h = height as usize;
    let total = w * h * 4;
    if src.len() < total || dst.len() < total {
        return FNV_OFFSET;
    }

    let is_pulse = (tick & 15) == 0;
    for y in 0..h {
        let up = (y + h - 1) % h;
        let down = (y + 1) % h;
        let row = y * w;
        let row_u = up * w;
        let row_d = down * w;
        for x in 0..w {
            let left = (x + w - 1) % w;
            let right = (x + 1) % w;

            let idx_c = (row + x) * 4;
            let idx_l = (row + left) * 4;
            let idx_r = (row + right) * 4;
            let idx_u = (row_u + x) * 4;
            let idx_d = (row_d + x) * 4;

            let heme_c = u32::from(src[idx_c]);
            let oxy_c = u32::from(src[idx_c + 1]);
            let iron_c = u32::from(src[idx_c + 2]);
            let rust_c = u32::from(src[idx_c + 3]);

            let heme_l = u32::from(src[idx_l]);
            let oxy_l = u32::from(src[idx_l + 1]);
            let rust_l = u32::from(src[idx_l + 3]);

            let heme_r = u32::from(src[idx_r]);
            let oxy_r = u32::from(src[idx_r + 1]);

            let heme_u = u32::from(src[idx_u]);
            let oxy_u = u32::from(src[idx_u + 1]);

            let heme_d = u32::from(src[idx_d]);
            let oxy_d = u32::from(src[idx_d + 1]);

            let inject = is_pulse && x == 0 && iron_c < 128;
            let pulse_heme = if inject { 48 } else { 0 };
            let pulse_oxy = if inject { 120 } else { 0 };

            let adv_heme = clamp_u32_255(
                (3 * heme_l + 2 * heme_c + heme_r + heme_u + heme_d) / 8 + pulse_heme,
            );
            let avg_oxy =
                clamp_u32_255((2 * oxy_l + 2 * oxy_c + oxy_r + oxy_u + oxy_d + pulse_oxy) / 7);

            let wall = (iron_c + rust_c) / 2;
            let flow_heme = if wall > 140 {
                (adv_heme * (255 - wall)) / 255
            } else {
                adv_heme
            };

            let raw_react = (iron_c * avg_oxy * (32 + (flow_heme / 2))) >> 15;
            let react = raw_react.min(iron_c.min(avg_oxy));

            let next_iron = iron_c - react;
            let rust_erosion = (rust_c * flow_heme) >> 10;
            let upstream_carry = (rust_l * heme_l) >> 10;

            let next_rust = clamp_i32_255(
                rust_c as i32 + react as i32 + upstream_carry as i32 - rust_erosion as i32,
            );
            let next_oxy =
                clamp_i32_255(avg_oxy as i32 - react as i32 + (flow_heme >> 4) as i32);
            let next_heme = clamp_i32_255(flow_heme as i32 - (react >> 2) as i32);

            dst[idx_c] = next_heme as u8;
            dst[idx_c + 1] = next_oxy as u8;
            dst[idx_c + 2] = next_iron as u8;
            dst[idx_c + 3] = next_rust as u8;
        }
    }

    fnv1a_64(&dst[..total])
}
