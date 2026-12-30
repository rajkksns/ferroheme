use ferroheme_kernels::encode_frame;

/// Deterministic splitmix64 PRNG so inputs are identical across machines and runs.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn range(&mut self, upper: u64) -> u64 {
        if upper == 0 {
            0
        } else {
            self.next_u64() % upper
        }
    }
}

/// Generates a randomized toroidal grid `[heme, oxygen, iron, rust]` for parity & bench testing.
pub fn generate_grid(width: u32, height: u32, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed ^ 0x1111_AAAA);
    let cells = (width as usize) * (height as usize);
    let mut buf = Vec::with_capacity(cells * 4);
    for _ in 0..cells {
        buf.push((rng.next_u64() & 0xFF) as u8);
        buf.push((rng.next_u64() & 0xFF) as u8);
        buf.push((rng.next_u64() & 0xFF) as u8);
        buf.push((rng.next_u64() & 0x7F) as u8);
    }
    buf
}

/// Generates a visually structured arterial vessel running through iron baffle plates.
pub fn generate_artery_scene(width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut buf = vec![0u8; w * h * 4];
    for y in 0..h {
        let cy = (h as i32) / 2;
        let y_i = y as i32;
        for x in 0..w {
            let x_i = x as i32;
            let idx = (y * w + x) * 4;

            // Gentle sinusoidal arterial lumen centered around cy
            let wave = (((x_i * 3) as f64) / 7.0).sin() * ((h as f64) * 0.14);
            let dist = ((y_i as f64) - (cy as f64) - wave).abs();
            let half_lumen = (h as f64) * 0.28;

            let (heme, oxy, iron, rust) = if dist < half_lumen {
                // Inside lumen: blood surging in from the left, sparse iron debris mid-stream
                let inlet = if x < w / 3 { 230 } else { 155 };
                let o2 = if x < w / 3 { 220 } else { 160 };
                let strut = if (x == w / 2 || x == (w * 3) / 4) && dist > half_lumen * 0.45 {
                    200
                } else {
                    18
                };
                (inlet, o2, strut, 4)
            } else if dist < half_lumen + 2.5 {
                // Iron-lined arterial wall exposed to oxygenated heme -> catalyzes rust!
                (60, 140, 235, 16)
            } else {
                // Outer iron bulkhead
                (8, 25, 220, 8)
            };

            buf[idx] = heme;
            buf[idx + 1] = oxy;
            buf[idx + 2] = iron;
            buf[idx + 3] = rust;
        }
    }
    buf
}

const VESSELS: &[&[u8]] = &[
    b"aorta.arch",
    b"carotid.l",
    b"carotid.r",
    b"subclavian",
    b"renal.l",
    b"renal.r",
    b"iliac.l",
    b"iliac.r",
    b"femoral.l",
    b"radial.r",
];

/// Generates a mixed valid + corrupt `FH01` telemetry stream.
pub fn generate_telemetry_stream(record_count: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed ^ 0x2222_BBBB);
    let mut stream = Vec::with_capacity(record_count * 40);

    for i in 0..record_count {
        // Inject occasional sync noise or a flipped CRC tag every ~9th frame
        if i > 0 && rng.range(9) == 0 {
            let noise_len = 1 + rng.range(6) as usize;
            for _ in 0..noise_len {
                let b = rng.range(255) as u8;
                stream.push(if b == b'F' { b'Z' } else { b });
            }
        }

        let kind = (1 + rng.range(3)) as u8;
        let flags = if rng.range(10) == 0 { 1u8 } else { 0u8 };
        let reading = (20 + rng.range(640)) as u16;
        let key = VESSELS[rng.range(VESSELS.len() as u64) as usize];
        let payload_len = (4 + rng.range(24)) as usize;
        let mut payload = Vec::with_capacity(payload_len);
        for _ in 0..payload_len {
            payload.push((rng.next_u64() & 0xFF) as u8);
        }

        let mut frame = encode_frame(kind, flags, reading, key, &payload);
        if rng.range(13) == 0 {
            // Flip a byte in the checksum tag to exercise corrupt-tag recovery
            frame[12] ^= 0x5A;
        }
        stream.extend_from_slice(&frame);
    }

    stream
}

/// Generates a directed weighted vascular network packed as 12-byte `(from, to, cost)` tuples.
pub fn generate_graph(node_count: u32, edge_count: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed ^ 0x3333_CCCC);
    let mut buf = Vec::with_capacity(edge_count * 12);
    let n = u64::from(node_count.max(1));

    // Add a backbone chain so most nodes are reachable
    for u in 0..node_count.saturating_sub(1) {
        let cost = (1 + rng.range(25)) as u32;
        buf.extend_from_slice(&u.to_le_bytes());
        buf.extend_from_slice(&(u + 1).to_le_bytes());
        buf.extend_from_slice(&cost.to_le_bytes());
    }

    let remaining = edge_count.saturating_sub(node_count.saturating_sub(1) as usize);
    for _ in 0..remaining {
        let from = rng.range(n) as u32;
        let to = rng.range(n) as u32;
        let cost = (1 + rng.range(500)) as u32;
        buf.extend_from_slice(&from.to_le_bytes());
        buf.extend_from_slice(&to.to_le_bytes());
        buf.extend_from_slice(&cost.to_le_bytes());
    }

    buf
}
