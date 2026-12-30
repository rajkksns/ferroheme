<p align="center">
  <img src="assets/hero.svg" alt="FERROHEME — Blood-lang × Rust Polyglot Simulation, C-ABI FFI &amp; WebAssembly Arena" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/rajkksns/ferroheme/actions/workflows/ci.yml"><img src="https://github.com/rajkksns/ferroheme/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://rajkksns.github.io/ferroheme/"><img src="https://img.shields.io/badge/live%20demo-WebAssembly%20Arena-d9383a" alt="Live Wasm Arena" /></a>
  <a href="https://github.com/rajkksns/ferroheme/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/release-v0.1.0-cf6a28" alt="Release v0.1.0" /></a>
  <img src="https://img.shields.io/badge/blood-0.0.28-eb6a6c" alt="Blood 0.0.28" />
  <a href="https://awesome-blood.com/"><img src="https://awesome-blood.com/badges/written-in-blood-dark.svg" alt="Written in Blood" /></a>
  <img src="https://img.shields.io/badge/rust-1.100%2B-e3955f" alt="Rust 1.100+" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-3ba776" alt="MIT License" /></a>
</p>

**Iron meets Ichor** — a polyglot **Blood-lang × Rust** simulation, C-ABI FFI, and WebAssembly hot-reload arena.

`ferroheme` runs three identical, deterministic, zero-float compute workloads across **four live execution backends** inside a single Rust host binary—verifying bit-exact output parity, live terminal simulation, sub-second `.blood` Wasm hot-reloading, and honest side-by-side benchmarks (`rustc 1.100.0` vs Anomaly's `blood 0.0.28`):

1. **`rust-native`** — direct static calls into `ferroheme-kernels`
2. **`blood-native`** — dynamic C-ABI calls into `libferroheme_blood.so` (`libloading` + `blood_last_trap_code()` verification)
3. **`rust-wasm`** — freestanding `ferroheme_rust.wasm` hosted in `wasmi` with deterministic fuel metering
4. **`blood-wasm`** — freestanding `ferroheme_blood.wasm` hosted in `wasmi` with deterministic fuel metering and live hot-swap

## Try It Live in Your Browser

Open the **[Live WebAssembly Arena → `rajkksns.github.io/ferroheme`](https://rajkksns.github.io/ferroheme/)** (zero installs):

- Runs the real compiled **`ferroheme_blood.wasm` (17.1 KB)** and **`ferroheme_rust.wasm` (30.2 KB)** modules side-by-side at 60 FPS on HTML5 `<canvas>`
- Click and drag to **inject arterial blood, weld iron baffles, seed ferric rust, or carve bypass channels** across 4 presets (`Artery`, `Stenosis Valve`, `Bifurcation`, `Iron Stent`)
- Switch to **Split (`Blood | Rust`)** view to visually verify identical frames while 64-bit FNV-1a digests check **bit-exact parity every tick**
- Click **Run Benchmarks** to execute `hemocorrode`, `veinwire`, and `stenosis` in your browser's own WebAssembly engine

---

## Architecture

```mermaid
flowchart LR
    subgraph Kernels["Shared Deterministic ABI (fh_*)"]
        B["blood/ferroheme_blood.blood<br/>(zero lifetimes, needs/fails)"]
        R["crates/ferroheme-kernels<br/>(safe Rust, 'a lifetimes)"]
    end

    B -->|"blood build --emit cdylib"| BSO["libferroheme_blood.so<br/>+ ferroheme_blood.h"]
    B -->|"blood build --target wasm32"| BWASM["ferroheme_blood.wasm<br/>(17.1 KB raw / 7.1 KB gz)"]
    R -->|"cargo build --target wasm32"| RWASM["ferroheme_rust.wasm<br/>(30.2 KB raw / 11.9 KB gz)"]
    R -->|"static rlib"| HOST

    BSO -->|"libloading + trap check"| HOST["ferroheme-cli<br/>(Rust Arena Host)"]
    BWASM -->|"wasmi (fuel + SIMD128)"| HOST
    RWASM -->|"wasmi (fuel)"| HOST

    HOST --> P["parity<br/>(300/300 bit-exact)"]
    HOST --> S["sim<br/>(truecolor ANSI / ASCII)"]
    HOST --> W["watch<br/>(hot-reload Blood Wasm)"]
    HOST --> BM["bench<br/>(latency, size & fuel)"]
```

## The Three Workloads

All three kernels use pure deterministic fixed-point integer arithmetic and 64-bit FNV-1a hashing so outputs are **100% bit-exact** across x86-64 native, `wasm32`, Rust, and Blood:

| Kernel | What it does |
|---|---|
| `fh_hemocorrode_step` | 2D toroidal reaction-diffusion cellular automaton over `[heme, oxygen, iron, rust]` channels — pulsatile oxygenated blood catalyzes rust on iron bulkheads and shears loose oxide downstream |
| `fh_veinwire_scan` | Zero-copy binary telemetry parser for framed `FH01` records with noise resynchronization, FNV-32 tag checking, alert counting, and dominant vessel slice tracking |
| `fh_stenosis_route` | CSR adjacency list + binary min-heap Dijkstra solver computing shortest vascular paths packed as `(dist << 32) \| node` |

---

## Side-by-Side: Borrowed Slices Without `'a` & Typed Effects

In `veinwire`, selecting the higher-scoring borrowed slice from two input frames shows the core ergonomic contrast between the two languages:

**Rust** ([`crates/ferroheme-kernels/src/veinwire.rs`](crates/ferroheme-kernels/src/veinwire.rs)) — explicit lifetime parameters:
```rust
pub fn dominant_slice<'a>(
    cur: &'a [u8],
    cur_score: u64,
    cand: &'a [u8],
    cand_score: u64,
) -> &'a [u8] {
    if cand_score > cur_score { cand } else { cur }
}
```

**Blood** ([`blood/ferroheme_blood.blood`](blood/ferroheme_blood.blood)) — inferred borrow origin, zero `'a`:
```blood
pub fn dominant_slice(cur: [u8], cur_score: u64, cand: [u8], cand_score: u64) -> [u8] {
    if cand_score > cur_score { cand } else { cur }
}
```

Blood also demonstrates compile-time service injection (`needs`/`provide`) and typed failure rows (`fails`) alongside the C/Wasm kernel exports:
```blood
pub service TelemetryClock {
    fn now_ms() -> u64;
}

pub layer TelemetryClock.Fixed: TelemetryClock {
    fn now_ms() -> u64 { 1_735_574_400_000 }
}

pub fn stamped_scan(stream: [u8]) -> (u64, u64) needs { TelemetryClock } fails { EmptyStream } {
    if stream.len() == 0 {
        fail EmptyStream {}
    }
    let ts = TelemetryClock.now_ms()
    let buf: [u8; 64] = [0; 64]
    let digest = veinwire_scan(stream, mut buf)
    (ts, digest)
}
```

---

## Verified Results & Benchmarks

Full generated report: [`BENCHMARKS.md`](BENCHMARKS.md) (`rustc 1.100.0` vs `blood 0.0.28`, `x86_64` Linux, `100` timed iterations per backend after warmup).

### Parity & Artifact Sizes (Freestanding, Zero Wasm Imports)

| Artifact | Raw Size | Gzip (best) | Ratio vs `rust-wasm` | Parity (25 seeds × 3 workloads) |
|---|---:|---:|---:|---|
| `ferroheme_rust.wasm` | 30,200 B | 11,865 B | 1.00× | `BIT-EXACT` |
| `ferroheme_blood.wasm` | **17,054 B** | **7,138 B** | **0.56× raw / 0.60× gz** | `BIT-EXACT` |
| `libferroheme_blood.so` | 127,176 B | 64,909 B | native cdylib | `BIT-EXACT` |

### Toolchain Loop & Hot-Reload

| Step | Blood | Rust (`ferroheme-kernels`) |
|---|---:|---:|
| `check` (no-op warm) | **11.1 ms** | 204.3 ms |
| `build --release` wasm32 (warm) | **12.0 ms** | 50.9 ms |
| `watch --once` (check + fresh wasm32 build + swap + smoke) | **10.6 ms check / 170.4 ms build** | — |

### Runtime Latency & Deterministic `wasmi` Fuel

| Workload | `rust-native` | `blood-native` | `rust-wasm` (fuel) | `blood-wasm` (fuel) |
|---|---:|---:|---:|---:|
| `hemocorrode` (64×32 grid) | **67.9 µs** | 81.1 µs | 402.6 µs (**838,552**) | **382.3 µs** (948,179) |
| `veinwire` (256 frames, 10 KB) | **8.7 µs** | 12.0 µs | **78.7 µs** (**150,950**) | 90.8 µs (231,974) |
| `stenosis` (128n, 768e Dijkstra) | **18.0 µs** | 19.7 µs | 196.9 µs (**457,214**) | **146.7 µs** (467,581) |

> **Notes on fairness:** `blood-wasm` enables Wasm `simd128` by default (hosted here with `wasmi`'s `simd` feature), while `rust-wasm` uses default `wasm32-unknown-unknown` target features. Blood keeps checked integer overflow enabled in `--release` and writes slice outputs via a `Vec<u8>` + `std.slice.copy_bytes` copy to `mut [u8]`. Both languages beat each other on different axes — Rust leads native latency and Wasm VM fuel, while Blood ships a **40% smaller gzipped Wasm binary** and **much faster warm check/rebuild loops**.

---

## Live Simulation Preview (`hemocorrode`)

Running `ferroheme sim --width 44 --height 20 --steps 24 --backend compare --ascii` (truecolor ANSI half-blocks `▀` are used when `--ascii` is omitted):

```text
=== tick   1/24 | heme=110 iron=87 rust=32 | digest=0x461098530d42763d | BIT-EXACT (rust-native == blood-native) ===
##########%%%###########%%%%###########%%%%#
%#######%%@@@%%#######%%%~~%%%#######%%%~~%%
@@%%%%@@@@@@@@@@~%%%%~%@@@@@@@~%%%%%~@@@@@@@
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@%@@@@@@@@@@
...
=== tick  24/24 | heme=80 iron=35 rust=80 | digest=0x85f5e9de209f01b6 | BIT-EXACT (rust-native == blood-native) ===
%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%%
%%%%%%%%%%%..%%%%%%%%%%%%%.%%%%%%%%%%%%%%.%%
~@@@~%%%~~@@@@@@@@@@%%%%%~~~~~~~~~%%~~~~~~~~
@@@@@@@@@@@@@@@@@@@@@@@@~~~~~@@@@@~~~~~~~~@@
```

Glyphs: `@` oxygenated blood · `~` flowing heme · `#` iron bulkhead · `%` iron oxide (rust) · `.` lumen void.

---

## Quickstart

### Prerequisites
- Rust toolchain + Wasm target: `rustup target add wasm32-unknown-unknown`
- `lld` (provides `wasm-ld` for Blood Wasm linking): `sudo apt-get install -y lld` (or `brew install llvm lld`)
- [Blood](https://blood-lang.org/) (`v0.0.28`): `curl -fsSL https://blood-lang.org/install.sh | sh && export PATH="$HOME/.blood/bin:$PATH"`

### Build & Run

```bash
# 1. Build libferroheme_blood.so, ferroheme_blood.h, ferroheme_blood.wasm, and ferroheme_rust.wasm
./scripts/build_artifacts.sh

# 2. Run both languages' native test suites
(cd blood && blood test)
cargo test --workspace

# 3. Verify bit-exact parity across all 4 backends x 3 workloads (25 seeds = 300 checks)
cargo run --release -p ferroheme-cli -- parity --seeds 25

# 4. Inspect compiled modules (imports, exports, raw & gzip sizes, memory pages)
cargo run --release -p ferroheme-cli -- inspect

# 5. Watch the arterial corrosion simulation (omit --ascii for truecolor ANSI half-blocks!)
cargo run --release -p ferroheme-cli -- sim --width 64 --height 28 --steps 48 --backend compare

# 6. Hot-reload blood/ferroheme_blood.blood into the running Wasm host on every save
cargo run --release -p ferroheme-cli -- watch

# 7. Reproduce BENCHMARKS.md
cargo run --release -p ferroheme-cli -- bench --iters 100 --markdown BENCHMARKS.md
```

## Repository Layout

```text
ferroheme/
├── assets/hero.svg              # Vector hero visual for README
├── blood/                       # Blood-lang package (`ferroheme_blood`) + inline tests
│   ├── package.blood
│   └── ferroheme_blood.blood
├── crates/
│   ├── ferroheme-kernels/       # Zero-dependency Rust crate (`rlib` + `cdylib` Wasm)
│   └── ferroheme-cli/           # Rust host: `libloading`, `wasmi`, renderer, bench & watcher
├── web/                         # Live browser Wasm arena deployed to GitHub Pages
│   ├── index.html
│   ├── styles.css
│   └── app.js
├── scripts/build_artifacts.sh   # Builds all native & Wasm artifacts into `artifacts/`
├── .github/workflows/
│   ├── ci.yml                   # End-to-end CI (Blood + Rust + 4-backend parity + hot-reload)
│   └── pages.yml                # Builds both .wasm modules & deploys GitHub Pages
├── BENCHMARKS.md                # Generated benchmark numbers from this host
└── LICENSE                      # MIT
```

## License

MIT © 2026 rajkksns
