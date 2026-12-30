use crate::{FNV_OFFSET, fnv1a_64, fnv1a_feed, read_u16_le, read_u32_le, write_u64_le};

/// Zero-copy view into a single parsed `FH01` telemetry frame.
/// Contrast with Blood, where `[u8]` views carry no `'a` lifetime annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketView<'a> {
    pub kind: u8,
    pub flags: u8,
    pub reading: u16,
    pub key: &'a [u8],
    pub payload: &'a [u8],
}

/// Selects the higher-scoring borrowed byte slice using explicit `'a` lifetimes.
///
/// Blood counterpart (`blood/ferroheme_blood.blood`):
/// ```text
/// pub fn dominant_slice(cur: [u8], cur_score: u64, cand: [u8], cand_score: u64) -> [u8]
/// ```
#[inline]
pub fn dominant_slice<'a>(
    cur: &'a [u8],
    cur_score: u64,
    cand: &'a [u8],
    cand_score: u64,
) -> &'a [u8] {
    if cand_score > cur_score { cand } else { cur }
}

#[inline]
fn has_fh01_magic(data: &[u8], pos: usize) -> bool {
    data[pos] == b'F' && data[pos + 1] == b'H' && data[pos + 2] == b'0' && data[pos + 3] == b'1'
}

/// Parses concatenated binary `FH01` frames, recovering past noise or corrupt tags,
/// and writes 8 little-endian `u64` metrics into `report[0..64]`.
pub fn veinwire_scan(stream: &[u8], report: &mut [u8]) -> u64 {
    if report.len() < 64 {
        return FNV_OFFSET;
    }

    let n = stream.len();
    let mut pos: usize = 0;
    let mut valid: u64 = 0;
    let mut corrupt: u64 = 0;
    let mut sum_readings: u64 = 0;
    let mut max_reading: u64 = 0;
    let mut critical: u64 = 0;
    let mut total_payload: u64 = 0;
    let mut dom_key: &[u8] = &stream[0..0];

    while pos < n {
        if pos + 16 > n || !has_fh01_magic(stream, pos) {
            corrupt += 1;
            let mut scan = pos + 1;
            while scan < n && stream[scan] != b'F' {
                scan += 1;
            }
            pos = scan;
            continue;
        }

        let kind = stream[pos + 4];
        let flags = stream[pos + 5];
        let key_len = usize::from(read_u16_le(stream, pos + 6));
        let val_len = usize::from(read_u16_le(stream, pos + 8));
        let reading = u64::from(read_u16_le(stream, pos + 10));
        let expected_tag = read_u32_le(stream, pos + 12);
        let frame_end = pos + 16 + key_len + val_len;

        if frame_end > n {
            corrupt += 1;
            pos += 4;
            continue;
        }

        let h = fnv1a_feed(FNV_OFFSET, stream, pos, pos + 12);
        let computed = (fnv1a_feed(h, stream, pos + 16, frame_end) & 0xFFFF_FFFF) as u32;
        if computed != expected_tag {
            corrupt += 1;
            pos += 4;
            continue;
        }

        let pkt = PacketView {
            kind,
            flags,
            reading: reading as u16,
            key: &stream[pos + 16..pos + 16 + key_len],
            payload: &stream[pos + 16 + key_len..frame_end],
        };

        valid += 1;
        sum_readings += u64::from(pkt.reading);
        total_payload += pkt.payload.len() as u64;
        if (pkt.flags & 1) != 0
            || (pkt.kind == 2 && pkt.reading < 70)
            || (pkt.kind == 3 && pkt.reading > 500)
        {
            critical += 1;
        }

        dom_key = dominant_slice(dom_key, max_reading, pkt.key, reading);
        if reading > max_reading {
            max_reading = reading;
        }
        pos = frame_end;
    }

    let dom_fnv = fnv1a_64(dom_key);
    write_u64_le(&mut report[0..8], valid);
    write_u64_le(&mut report[8..16], corrupt);
    write_u64_le(&mut report[16..24], sum_readings);
    write_u64_le(&mut report[24..32], max_reading);
    write_u64_le(&mut report[32..40], critical);
    write_u64_le(&mut report[40..48], dom_fnv);
    write_u64_le(&mut report[48..56], dom_key.len() as u64);
    write_u64_le(&mut report[56..64], total_payload);
    fnv1a_64(&report[..64])
}

/// Helper used by tests and CLI generators to encode a valid `FH01` telemetry frame.
pub fn encode_frame(kind: u8, flags: u8, reading: u16, key: &[u8], val: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(16 + key.len() + val.len());
    f.extend_from_slice(b"FH01");
    f.push(kind);
    f.push(flags);
    f.extend_from_slice(&(key.len() as u16).to_le_bytes());
    f.extend_from_slice(&(val.len() as u16).to_le_bytes());
    f.extend_from_slice(&reading.to_le_bytes());

    let mut h = fnv1a_feed(FNV_OFFSET, &f, 0, 12);
    h = fnv1a_feed(h, key, 0, key.len());
    h = fnv1a_feed(h, val, 0, val.len());
    f.extend_from_slice(&((h & 0xFFFF_FFFF) as u32).to_le_bytes());
    f.extend_from_slice(key);
    f.extend_from_slice(val);
    f
}
