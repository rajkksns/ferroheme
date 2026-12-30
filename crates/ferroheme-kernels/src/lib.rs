pub mod hemocorrode;
pub mod stenosis;
pub mod veinwire;

pub use hemocorrode::hemocorrode_step;
pub use stenosis::stenosis_route;
pub use veinwire::{PacketView, dominant_slice, encode_frame, veinwire_scan};

pub const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
pub const FNV_PRIME: u64 = 1_099_511_628_211;
pub const INF_DIST: u32 = u32::MAX;

#[inline]
pub fn fnv1a_feed(mut h: u64, data: &[u8], start: usize, end: usize) -> u64 {
    for &b in &data[start..end] {
        h = (h ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    h
}

#[inline]
pub fn fnv1a_64(data: &[u8]) -> u64 {
    fnv1a_feed(FNV_OFFSET, data, 0, data.len())
}

#[inline]
pub fn read_u16_le(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([data[off], data[off + 1]])
}

#[inline]
pub fn read_u32_le(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

#[inline]
pub fn write_u32_le(dst: &mut [u8], v: u32) {
    dst[..4].copy_from_slice(&v.to_le_bytes());
}

#[inline]
pub fn write_u64_le(dst: &mut [u8], v: u64) {
    dst[..8].copy_from_slice(&v.to_le_bytes());
}

// --- C / WebAssembly exported ABI (mirrors Blood's `@export("fh_*")`) ---

/// Allocates a buffer in linear memory for Wasm host-to-guest transfers.
#[unsafe(no_mangle)]
pub extern "C" fn fh_alloc(size: usize, align: usize) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    let eff_align = align.max(1).next_power_of_two();
    let Ok(layout) = std::alloc::Layout::from_size_align(size, eff_align) else {
        return std::ptr::null_mut();
    };
    unsafe { std::alloc::alloc(layout) }
}

/// Releases a buffer allocated via `fh_alloc(size, 16)`.
///
/// # Safety
/// `ptr` must have been returned by `fh_alloc(size, 16)` and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fh_free(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if let Ok(layout) = std::alloc::Layout::from_size_align(size, 16) {
        unsafe { std::alloc::dealloc(ptr, layout) };
    }
}

/// # Safety
/// `src_ptr` and `dst_ptr` must be valid, non-overlapping slices of length `src_len`/`dst_len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fh_hemocorrode_step(
    src_ptr: *const u8,
    src_len: usize,
    dst_ptr: *mut u8,
    dst_len: usize,
    width: u32,
    height: u32,
    tick: u32,
) -> u64 {
    let src = if src_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(src_ptr, src_len) }
    };
    let dst = if dst_len == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(dst_ptr, dst_len) }
    };
    hemocorrode_step(src, dst, width, height, tick)
}

/// # Safety
/// `src_ptr` and `dst_ptr` must be valid, non-overlapping slices of length `src_len`/`dst_len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fh_veinwire_scan(
    src_ptr: *const u8,
    src_len: usize,
    dst_ptr: *mut u8,
    dst_len: usize,
) -> u64 {
    let src = if src_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(src_ptr, src_len) }
    };
    let dst = if dst_len == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(dst_ptr, dst_len) }
    };
    veinwire_scan(src, dst)
}

/// # Safety
/// `src_ptr` and `dst_ptr` must be valid, non-overlapping slices of length `src_len`/`dst_len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fh_stenosis_route(
    src_ptr: *const u8,
    src_len: usize,
    dst_ptr: *mut u8,
    dst_len: usize,
    node_count: u32,
    src_node: u32,
) -> u64 {
    let src = if src_len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(src_ptr, src_len) }
    };
    let dst = if dst_len == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(dst_ptr, dst_len) }
    };
    stenosis_route(src, dst, node_count, src_node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dominant_slice_picks_higher_score() {
        assert_eq!(dominant_slice(b"aorta", 120, b"carotid", 240), b"carotid");
        assert_eq!(dominant_slice(b"aorta", 300, b"carotid", 240), b"aorta");
    }

    #[test]
    fn hemocorrode_oxidizes_iron() {
        let src = [180u8, 200, 180, 10].repeat(4);
        let mut dst = [0u8; 16];
        let digest = hemocorrode_step(&src, &mut dst, 2, 2, 0);
        assert_ne!(digest, FNV_OFFSET);
        assert!(dst[2] < 180);
        assert!(dst[3] > 10);
    }

    #[test]
    fn veinwire_recovers_past_noise() {
        let mut stream = vec![b'X', b'Y'];
        stream.extend(encode_frame(1, 0, 120, b"aorta", b"ok"));
        stream.extend(encode_frame(3, 0, 620, b"iliac.l", b"warn"));
        let mut report = [0u8; 64];
        let digest = veinwire_scan(&stream, &mut report);
        assert_ne!(digest, FNV_OFFSET);
        assert_eq!(u64::from_le_bytes(report[0..8].try_into().unwrap()), 2);
        assert_eq!(u64::from_le_bytes(report[8..16].try_into().unwrap()), 1);
        assert_eq!(u64::from_le_bytes(report[24..32].try_into().unwrap()), 620);
        assert_eq!(u64::from_le_bytes(report[32..40].try_into().unwrap()), 1);
        assert_eq!(u64::from_le_bytes(report[48..56].try_into().unwrap()), 7);
    }

    #[test]
    fn stenosis_computes_shortest_paths() {
        let mut graph = Vec::new();
        for (u, v, c) in [(0u32, 1u32, 10u32), (1, 2, 5), (0, 2, 25)] {
            graph.extend_from_slice(&u.to_le_bytes());
            graph.extend_from_slice(&v.to_le_bytes());
            graph.extend_from_slice(&c.to_le_bytes());
        }
        let mut out = [0u8; 16];
        let digest = stenosis_route(&graph, &mut out, 4, 0);
        assert_ne!(digest, FNV_OFFSET);
        assert_eq!(read_u32_le(&out, 0), 0);
        assert_eq!(read_u32_le(&out, 4), 10);
        assert_eq!(read_u32_le(&out, 8), 15);
        assert_eq!(read_u32_le(&out, 12), INF_DIST);
    }
}
