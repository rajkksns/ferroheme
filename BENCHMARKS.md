# Ferroheme Benchmarks

Measured on this host with `rustc 1.100.0 (0ef1bc386 2026-11-09)` and `blood 0.0.28 (#de7e0ab5, store vintage #b6a0044a)` (`100` timed iterations per backend after warmup).

## Artifact Sizes

| Artifact | Raw Bytes | Gzip (best) | Ratio vs `rust-wasm` |
|---|---:|---:|---:|
| `ferroheme_rust.wasm` | 30200 B | 11865 B | 1.00× |
| `ferroheme_blood.wasm` | 17054 B | 7138 B | 0.56× raw / 0.60× gz |
| `libferroheme_blood.so` | 127176 B | 64909 B | native cdylib |

## Toolchain Latency (Warm Incremental Loop)

| Step | Blood | Rust (`ferroheme-kernels`) |
|---|---:|---:|
| `check` (no-op warm) | 11.1 ms | 204.3 ms |
| `build --release` wasm32 (warm) | 12.0 ms | 50.9 ms |

## Runtime Latency & Deterministic Wasm Fuel

### hemocorrode (64x32 toroidal grid, 1 step)

| Backend | Median (µs) | Mean (µs) | `wasmi` Fuel |
|---|---:|---:|---:|
| `rust-native` | 67.9 | 121.1 | — |
| `blood-native` | 81.1 | 166.6 | — |
| `rust-wasm` | 402.6 | 480.7 | 838552 |
| `blood-wasm` | 382.3 | 409.6 | 948179 |

### veinwire (256 frames + noise, 10345 B)

| Backend | Median (µs) | Mean (µs) | `wasmi` Fuel |
|---|---:|---:|---:|
| `rust-native` | 8.7 | 9.0 | — |
| `blood-native` | 12.0 | 13.1 | — |
| `rust-wasm` | 78.7 | 90.2 | 150950 |
| `blood-wasm` | 90.8 | 103.3 | 231974 |

### stenosis (128 nodes, 768 edges, Dijkstra)

| Backend | Median (µs) | Mean (µs) | `wasmi` Fuel |
|---|---:|---:|---:|
| `rust-native` | 18.0 | 19.1 | — |
| `blood-native` | 19.7 | 21.1 | — |
| `rust-wasm` | 196.9 | 228.8 | 457214 |
| `blood-wasm` | 146.7 | 164.6 | 467581 |

