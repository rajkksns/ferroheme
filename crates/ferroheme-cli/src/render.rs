use std::fmt::Write as _;

/// Classifies a `[heme, oxygen, iron, rust]` cell into an ASCII glyph or ANSI RGB color.
fn cell_style(heme: u8, oxy: u8, iron: u8, rust: u8) -> (char, (u8, u8, u8)) {
    if rust > 45 && rust >= heme.saturating_sub(30) {
        // Burnt oxide / rust scale
        let boost = (rust / 2).min(110);
        ('%', (145u8.saturating_add(boost / 2), 68u8.saturating_add(boost / 4), 22))
    } else if iron > 155 {
        // Structural iron bulkhead
        ('#', (iron / 2 + 15, iron / 2 + 20, iron / 2 + 30))
    } else if heme > 130 && oxy > 120 {
        // Bright oxygenated arterial blood
        ('@', (220, 42u8.saturating_add(oxy / 4), 52u8.saturating_add(oxy / 5)))
    } else if heme > 55 {
        // Venous / flowing heme
        ('~', (85u8.saturating_add(heme / 2), 18, 28))
    } else {
        // Low-activity void
        ('.', (18, 16, 22))
    }
}

pub fn render_grid(grid: &[u8], width: u32, height: u32, ascii: bool) -> String {
    let w = width as usize;
    let h = height as usize;
    let mut out = String::with_capacity(w * h * if ascii { 2 } else { 24 });

    if ascii {
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let (ch, _) = cell_style(grid[idx], grid[idx + 1], grid[idx + 2], grid[idx + 3]);
                out.push(ch);
            }
            out.push('\n');
        }
    } else {
        // Pack 2 simulation rows per terminal line using ANSI truecolor upper half-block `▀`
        let mut y = 0;
        while y < h {
            for x in 0..w {
                let top_i = (y * w + x) * 4;
                let (_, (tr, tg, tb)) = cell_style(
                    grid[top_i],
                    grid[top_i + 1],
                    grid[top_i + 2],
                    grid[top_i + 3],
                );
                let (br, bg, bb) = if y + 1 < h {
                    let bot_i = ((y + 1) * w + x) * 4;
                    cell_style(
                        grid[bot_i],
                        grid[bot_i + 1],
                        grid[bot_i + 2],
                        grid[bot_i + 3],
                    )
                    .1
                } else {
                    (18, 16, 22)
                };
                let _ = write!(
                    out,
                    "\x1b[38;2;{tr};{tg};{tb};48;2;{br};{bg};{bb}m\u{2580}"
                );
            }
            out.push_str("\x1b[0m\n");
            y += 2;
        }
    }

    out
}

pub struct ChannelStats {
    pub avg_heme: u64,
    pub avg_iron: u64,
    pub avg_rust: u64,
}

pub fn summarize_grid(grid: &[u8]) -> ChannelStats {
    let cells = (grid.len() / 4).max(1) as u64;
    let mut heme = 0u64;
    let mut iron = 0u64;
    let mut rust = 0u64;
    for chunk in grid.chunks_exact(4) {
        heme += u64::from(chunk[0]);
        iron += u64::from(chunk[2]);
        rust += u64::from(chunk[3]);
    }
    ChannelStats {
        avg_heme: heme / cells,
        avg_iron: iron / cells,
        avg_rust: rust / cells,
    }
}
