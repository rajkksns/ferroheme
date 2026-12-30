mod backends;
mod bench;
mod render;
mod watch;
mod workloads;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use backends::KernelBackend;
use backends::native_blood::NativeBloodBackend;
use backends::native_rust::NativeRustBackend;
use backends::wasm_host::{WasmBackend, gzip_size};
use render::{render_grid, summarize_grid};
use workloads::{generate_artery_scene, generate_graph, generate_grid, generate_telemetry_stream};

#[derive(Parser)]
#[command(
    name = "ferroheme",
    version,
    about = "Iron meets Ichor — Blood-lang x Rust polyglot simulation, C-ABI FFI & WebAssembly arena"
)]
struct Cli {
    /// Repository root containing `artifacts/` and `blood/`
    #[arg(long, default_value = ".")]
    root: PathBuf,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Verify bit-exact parity across all 4 backends and all 3 workloads
    Parity {
        #[arg(long, default_value_t = 25)]
        seeds: u64,
    },
    /// Run the arterial blood-flow & iron-corrosion simulation in the terminal
    Sim {
        #[arg(long, default_value_t = 48)]
        width: u32,
        #[arg(long, default_value_t = 24)]
        height: u32,
        #[arg(long, default_value_t = 30)]
        steps: u32,
        /// `compare` runs Rust & Blood side-by-side and asserts bit-exactness every tick
        #[arg(long, default_value = "compare")]
        backend: String,
        #[arg(long)]
        ascii: bool,
    },
    /// Measure toolchain latency, raw/gzip Wasm sizes, `wasmi` fuel, and runtime throughput
    Bench {
        #[arg(long, default_value_t = 100)]
        iters: usize,
        #[arg(long)]
        markdown: Option<PathBuf>,
    },
    /// Watch `blood/ferroheme_blood.blood`, rebuild Wasm, hot-swap & verify parity
    Watch {
        #[arg(long)]
        once: bool,
    },
    /// Inspect compiled Blood/Rust artifacts, Wasm imports/exports, and sizes
    Inspect,
}

fn load_all_backends(
    root: &Path,
) -> Result<(NativeRustBackend, NativeBloodBackend, WasmBackend, WasmBackend), String> {
    let artifacts = root.join("artifacts");
    let blood_so = artifacts.join("libferroheme_blood.so");
    let blood_wasm = artifacts.join("ferroheme_blood.wasm");
    let rust_wasm = artifacts.join("ferroheme_rust.wasm");

    let rn = NativeRustBackend;
    let bn = NativeBloodBackend::load(&blood_so)?;
    let rw = WasmBackend::load("rust-wasm", &rust_wasm, "fh_alloc", "fh_free")?;
    let bw = WasmBackend::load("blood-wasm", &blood_wasm, "blood_alloc", "blood_free")?;
    Ok((rn, bn, rw, bw))
}

fn run_parity(root: &Path, seeds: u64) -> Result<(), String> {
    let (mut rn, mut bn, mut rw, mut bw) = load_all_backends(root)?;
    let mut backends: [&mut dyn KernelBackend; 4] = [&mut rn, &mut bn, &mut rw, &mut bw];

    println!("Running {seeds}-seed parity matrix across 4 backends x 3 workloads...\n");

    let mut total_checks = 0u64;
    for seed in 0..seeds {
        // 1. hemocorrode (vary grid size & tick)
        let w = 8 + ((seed % 5) as u32) * 8;
        let h = 6 + ((seed % 4) as u32) * 4;
        let tick = (seed as u32) * 5;
        let grid = generate_grid(w, h, seed);
        let mut base_dst = vec![0u8; grid.len()];
        let base_out = backends[0].hemocorrode_step(&grid, &mut base_dst, w, h, tick)?;
        total_checks += 1;
        for b in &mut backends[1..] {
            let mut dst = vec![0u8; grid.len()];
            let out = b.hemocorrode_step(&grid, &mut dst, w, h, tick)?;
            if out.digest != base_out.digest || dst != base_dst {
                return Err(format!(
                    "MISMATCH hemocorrode seed={seed} backend={}: base={:#018x} got={:#018x}",
                    b.name(),
                    base_out.digest,
                    out.digest
                ));
            }
            total_checks += 1;
        }

        // 2. veinwire
        let recs = 16 + ((seed % 7) as usize) * 24;
        let stream = generate_telemetry_stream(recs, seed);
        let mut base_rep = [0u8; 64];
        let base_out = backends[0].veinwire_scan(&stream, &mut base_rep)?;
        total_checks += 1;
        for b in &mut backends[1..] {
            let mut rep = [0u8; 64];
            let out = b.veinwire_scan(&stream, &mut rep)?;
            if out.digest != base_out.digest || rep != base_rep {
                return Err(format!(
                    "MISMATCH veinwire seed={seed} backend={}: base={:#018x} got={:#018x}",
                    b.name(),
                    base_out.digest,
                    out.digest
                ));
            }
            total_checks += 1;
        }

        // 3. stenosis
        let nodes = 12 + ((seed % 6) as u32) * 16;
        let edges = (nodes as usize) * 4;
        let src_node = (seed as u32) % nodes;
        let graph = generate_graph(nodes, edges, seed);
        let mut base_dist = vec![0u8; (nodes as usize) * 4];
        let base_out = backends[0].stenosis_route(&graph, &mut base_dist, nodes, src_node)?;
        total_checks += 1;
        for b in &mut backends[1..] {
            let mut dist = vec![0u8; (nodes as usize) * 4];
            let out = b.stenosis_route(&graph, &mut dist, nodes, src_node)?;
            if out.digest != base_out.digest || dist != base_dist {
                return Err(format!(
                    "MISMATCH stenosis seed={seed} backend={}: base={:#018x} got={:#018x}",
                    b.name(),
                    base_out.digest,
                    out.digest
                ));
            }
            total_checks += 1;
        }
    }

    println!("| Backend | hemocorrode | veinwire | stenosis |");
    println!("|---|---|---|---|");
    for b in &backends {
        println!("| `{}` | BIT-EXACT | BIT-EXACT | BIT-EXACT |", b.name());
    }
    println!("\nOK: {total_checks} backend evaluations matched bit-for-bit across {seeds} seeds.");
    Ok(())
}

fn run_sim(
    root: &Path,
    width: u32,
    height: u32,
    steps: u32,
    backend_mode: &str,
    ascii: bool,
) -> Result<(), String> {
    let mut cur = generate_artery_scene(width, height);
    let mut next_rust = vec![0u8; cur.len()];
    let mut next_blood = vec![0u8; cur.len()];

    let mut rust = NativeRustBackend;
    let mut blood_opt = match backend_mode {
        "rust" => None,
        "blood" | "compare" => Some(NativeBloodBackend::load(
            &root.join("artifacts").join("libferroheme_blood.so"),
        )?),
        "wasm" | "blood-wasm" => None,
        other => {
            return Err(format!(
                "unknown --backend '{other}' (expected compare|rust|blood|blood-wasm)"
            ));
        }
    };
    let mut wasm_opt = if backend_mode == "blood-wasm" || backend_mode == "wasm" {
        Some(WasmBackend::load(
            "blood-wasm",
            &root.join("artifacts").join("ferroheme_blood.wasm"),
            "blood_alloc",
            "blood_free",
        )?)
    } else {
        None
    };

    let mid = steps / 2;
    for tick in 0..steps {
        let r_out = rust.hemocorrode_step(&cur, &mut next_rust, width, height, tick)?;
        let last_digest = r_out.digest;

        if let Some(blood) = blood_opt.as_mut() {
            let b_out = blood.hemocorrode_step(&cur, &mut next_blood, width, height, tick)?;
            if b_out.digest != r_out.digest || next_blood != next_rust {
                return Err(format!(
                    "sim parity mismatch at tick {tick}: rust={:#018x} blood={:#018x}",
                    r_out.digest, b_out.digest
                ));
            }
        }
        if let Some(wasm) = wasm_opt.as_mut() {
            let w_out = wasm.hemocorrode_step(&cur, &mut next_blood, width, height, tick)?;
            if w_out.digest != r_out.digest || next_blood != next_rust {
                return Err(format!(
                    "sim parity mismatch at tick {tick}: rust={:#018x} blood-wasm={:#018x}",
                    r_out.digest, w_out.digest
                ));
            }
        }

        std::mem::swap(&mut cur, &mut next_rust);

        if tick == 0 || tick == mid || tick + 1 == steps {
            let stats = summarize_grid(&cur);
            let badge = match backend_mode {
                "compare" => "BIT-EXACT (rust-native == blood-native)",
                "blood-wasm" | "wasm" => "BIT-EXACT (rust-native == blood-wasm)",
                "blood" => "blood-native verified",
                _ => "rust-native",
            };
            println!(
                "=== tick {:>3}/{} | heme={} iron={} rust={} | digest={:#018x} | {} ===",
                tick + 1,
                steps,
                stats.avg_heme,
                stats.avg_iron,
                stats.avg_rust,
                last_digest,
                badge
            );
            print!("{}", render_grid(&cur, width, height, ascii));
        }
    }

    Ok(())
}

fn run_inspect(root: &Path) -> Result<(), String> {
    let artifacts = root.join("artifacts");
    let blood_so = artifacts.join("libferroheme_blood.so");
    let blood_wasm_path = artifacts.join("ferroheme_blood.wasm");
    let rust_wasm_path = artifacts.join("ferroheme_rust.wasm");

    let so_bytes = std::fs::read(&blood_so).map_err(|e| e.to_string())?;
    let rw = WasmBackend::load("rust-wasm", &rust_wasm_path, "fh_alloc", "fh_free")?;
    let bw = WasmBackend::load("blood-wasm", &blood_wasm_path, "blood_alloc", "blood_free")?;

    println!("=== Artifact Inspection ===");
    println!(
        "libferroheme_blood.so : {} B raw | {} B gzip",
        so_bytes.len(),
        gzip_size(&so_bytes)
    );
    for host in [&rw, &bw] {
        println!(
            "\n[{}] raw={} B | gzip={} B | initial_pages={} ({} KiB)",
            host.name(),
            host.info.raw_bytes,
            host.info.gzip_bytes,
            host.info.initial_pages,
            host.info.initial_pages * 64
        );
        println!("  imports: {}", if host.info.imports.is_empty() { "(none — freestanding)".to_string() } else { host.info.imports.join(", ") });
        println!("  exports: {}", host.info.exports.join(", "));
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    let res = match &cli.cmd {
        Cmd::Parity { seeds } => run_parity(&cli.root, *seeds),
        Cmd::Sim {
            width,
            height,
            steps,
            backend,
            ascii,
        } => run_sim(&cli.root, *width, *height, *steps, backend, *ascii),
        Cmd::Bench { iters, markdown } => {
            bench::run_bench(&cli.root, *iters, markdown.as_deref())
        }
        Cmd::Watch { once } => watch::run_watch(&cli.root, *once),
        Cmd::Inspect => run_inspect(&cli.root),
    };
    if let Err(err) = res {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
