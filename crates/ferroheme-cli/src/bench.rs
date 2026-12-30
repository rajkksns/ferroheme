use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::backends::KernelBackend;
use crate::backends::native_blood::NativeBloodBackend;
use crate::backends::native_rust::NativeRustBackend;
use crate::backends::wasm_host::{WasmBackend, gzip_size};
use crate::watch::resolve_blood_bin;
use crate::workloads::{generate_graph, generate_grid, generate_telemetry_stream};

struct TimingRow {
    backend: String,
    median_us: f64,
    mean_us: f64,
    fuel: Option<u64>,
}

fn measure_median_mean<F>(iters: usize, mut f: F) -> Result<(f64, f64, Option<u64>), String>
where
    F: FnMut() -> Result<Option<u64>, String>,
{
    // Warm up
    let fuel = f()?;
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t0 = Instant::now();
        let _ = f()?;
        samples.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let median = samples[samples.len() / 2];
    let mean = samples.iter().sum::<f64>() / (samples.len() as f64);
    Ok((median, mean, fuel))
}

fn time_cmd(mut cmd: Command) -> Result<Duration, String> {
    let t0 = Instant::now();
    let status = cmd.status().map_err(|e| format!("failed to spawn: {e}"))?;
    let dt = t0.elapsed();
    if !status.success() {
        return Err(format!("benchmark command exited with {status}"));
    }
    Ok(dt)
}

fn run_workload_suite(
    backends: &mut [&mut dyn KernelBackend],
    iters: usize,
) -> Result<Vec<(String, Vec<TimingRow>)>, String> {
    let grid = generate_grid(64, 32, 77);
    let mut grid_dst = vec![0u8; grid.len()];
    let stream = generate_telemetry_stream(256, 77);
    let mut report = [0u8; 64];
    let graph = generate_graph(128, 768, 77);
    let mut dist = vec![0u8; 128 * 4];

    let mut sections = Vec::new();

    // Workload 1: hemocorrode
    let mut rows = Vec::new();
    for b in backends.iter_mut() {
        let (med, mean, fuel) = measure_median_mean(iters, || {
            let out = b.hemocorrode_step(&grid, &mut grid_dst, 64, 32, 8)?;
            Ok(out.fuel)
        })?;
        rows.push(TimingRow {
            backend: b.name().to_string(),
            median_us: med,
            mean_us: mean,
            fuel,
        });
    }
    sections.push(("hemocorrode (64x32 toroidal grid, 1 step)".to_string(), rows));

    // Workload 2: veinwire
    let mut rows = Vec::new();
    for b in backends.iter_mut() {
        let (med, mean, fuel) = measure_median_mean(iters, || {
            let out = b.veinwire_scan(&stream, &mut report)?;
            Ok(out.fuel)
        })?;
        rows.push(TimingRow {
            backend: b.name().to_string(),
            median_us: med,
            mean_us: mean,
            fuel,
        });
    }
    sections.push((
        format!("veinwire (256 frames + noise, {} B)", stream.len()),
        rows,
    ));

    // Workload 3: stenosis
    let mut rows = Vec::new();
    for b in backends.iter_mut() {
        let (med, mean, fuel) = measure_median_mean(iters, || {
            let out = b.stenosis_route(&graph, &mut dist, 128, 0)?;
            Ok(out.fuel)
        })?;
        rows.push(TimingRow {
            backend: b.name().to_string(),
            median_us: med,
            mean_us: mean,
            fuel,
        });
    }
    sections.push(("stenosis (128 nodes, 768 edges, Dijkstra)".to_string(), rows));

    Ok(sections)
}

pub fn run_bench(root: &Path, iters: usize, markdown_out: Option<&Path>) -> Result<(), String> {
    let artifacts = root.join("artifacts");
    let blood_so_path = artifacts.join("libferroheme_blood.so");
    let blood_wasm_path = artifacts.join("ferroheme_blood.wasm");
    let rust_wasm_path = artifacts.join("ferroheme_rust.wasm");

    let blood_bin = resolve_blood_bin()?;
    let blood_ver = String::from_utf8_lossy(
        &Command::new(&blood_bin)
            .arg("--version")
            .output()
            .map_err(|e| e.to_string())?
            .stdout,
    )
    .trim()
    .to_string();
    let rust_ver = String::from_utf8_lossy(
        &Command::new("rustc")
            .arg("--version")
            .output()
            .map_err(|e| e.to_string())?
            .stdout,
    )
    .trim()
    .to_string();

    // Artifact sizes
    let blood_so_raw = std::fs::read(&blood_so_path).map_err(|e| e.to_string())?;
    let blood_wasm_raw = std::fs::read(&blood_wasm_path).map_err(|e| e.to_string())?;
    let rust_wasm_raw = std::fs::read(&rust_wasm_path).map_err(|e| e.to_string())?;

    let blood_so_gz = gzip_size(&blood_so_raw);
    let blood_wasm_gz = gzip_size(&blood_wasm_raw);
    let rust_wasm_gz = gzip_size(&rust_wasm_raw);

    // Toolchain warm check & release Wasm build timings
    let blood_dir = root.join("blood");
    let mut b_chk = Command::new(&blood_bin);
    b_chk.current_dir(&blood_dir).arg("check");
    let blood_check_ms = time_cmd(b_chk)?.as_secs_f64() * 1000.0;

    let mut c_chk = Command::new("cargo");
    c_chk
        .current_dir(root)
        .args(["check", "-p", "ferroheme-kernels"]);
    let cargo_check_ms = time_cmd(c_chk)?.as_secs_f64() * 1000.0;

    // Force fresh Wasm artifact emit (keep incremental caches warm as realistic dev loop)
    let mut b_wasm = Command::new(&blood_bin);
    b_wasm
        .current_dir(&blood_dir)
        .args([
            "build",
            "ferroheme_blood",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "--emit",
            "cdylib",
            "-o",
        ])
        .arg(&blood_wasm_path);
    let blood_wasm_build_ms = time_cmd(b_wasm)?.as_secs_f64() * 1000.0;

    let mut c_wasm = Command::new("cargo");
    c_wasm.current_dir(root).args([
        "build",
        "-p",
        "ferroheme-kernels",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
    ]);
    let cargo_wasm_build_ms = time_cmd(c_wasm)?.as_secs_f64() * 1000.0;

    // Runtime & fuel across all 4 backends
    let mut rust_native = NativeRustBackend;
    let mut blood_native = NativeBloodBackend::load(&blood_so_path)?;
    let mut rust_wasm = WasmBackend::load("rust-wasm", &rust_wasm_path, "fh_alloc", "fh_free")?;
    let mut blood_wasm =
        WasmBackend::load("blood-wasm", &blood_wasm_path, "blood_alloc", "blood_free")?;

    let mut all: [&mut dyn KernelBackend; 4] = [
        &mut rust_native,
        &mut blood_native,
        &mut rust_wasm,
        &mut blood_wasm,
    ];
    let sections = run_workload_suite(&mut all, iters)?;

    // Build markdown report
    let mut md = String::new();
    let _ = writeln!(md, "# Ferroheme Benchmarks\n");
    let _ = writeln!(
        md,
        "Measured on this host with `{rust_ver}` and `{blood_ver}` (`{iters}` timed iterations per backend after warmup).\n"
    );
    let _ = writeln!(md, "## Artifact Sizes\n");
    let _ = writeln!(
        md,
        "| Artifact | Raw Bytes | Gzip (best) | Ratio vs `rust-wasm` |"
    );
    let _ = writeln!(md, "|---|---:|---:|---:|");
    let _ = writeln!(
        md,
        "| `ferroheme_rust.wasm` | {} B | {} B | 1.00× |",
        rust_wasm_raw.len(),
        rust_wasm_gz
    );
    let raw_ratio = (blood_wasm_raw.len() as f64) / (rust_wasm_raw.len().max(1) as f64);
    let gz_ratio = (blood_wasm_gz as f64) / (rust_wasm_gz.max(1) as f64);
    let _ = writeln!(
        md,
        "| `ferroheme_blood.wasm` | {} B | {} B | {:.2}× raw / {:.2}× gz |",
        blood_wasm_raw.len(),
        blood_wasm_gz,
        raw_ratio,
        gz_ratio
    );
    let _ = writeln!(
        md,
        "| `libferroheme_blood.so` | {} B | {} B | native cdylib |",
        blood_so_raw.len(),
        blood_so_gz
    );

    let _ = writeln!(md, "\n## Toolchain Latency (Warm Incremental Loop)\n");
    let _ = writeln!(md, "| Step | Blood | Rust (`ferroheme-kernels`) |");
    let _ = writeln!(md, "|---|---:|---:|");
    let _ = writeln!(
        md,
        "| `check` (no-op warm) | {:.1} ms | {:.1} ms |",
        blood_check_ms, cargo_check_ms
    );
    let _ = writeln!(
        md,
        "| `build --release` wasm32 (warm) | {:.1} ms | {:.1} ms |",
        blood_wasm_build_ms, cargo_wasm_build_ms
    );

    let _ = writeln!(md, "\n## Runtime Latency & Deterministic Wasm Fuel\n");
    for (title, rows) in &sections {
        let _ = writeln!(md, "### {title}\n");
        let _ = writeln!(md, "| Backend | Median (µs) | Mean (µs) | `wasmi` Fuel |");
        let _ = writeln!(md, "|---|---:|---:|---:|");
        for r in rows {
            let fuel_str = match r.fuel {
                Some(f) => format!("{f}"),
                None => "—".to_string(),
            };
            let _ = writeln!(
                md,
                "| `{}` | {:.1} | {:.1} | {} |",
                r.backend, r.median_us, r.mean_us, fuel_str
            );
        }
        let _ = writeln!(md);
    }

    print!("{md}");
    if let Some(out_path) = markdown_out {
        std::fs::write(out_path, &md)
            .map_err(|e| format!("failed to write {}: {e}", out_path.display()))?;
        println!("Wrote benchmark report to {}", out_path.display());
    }

    Ok(())
}
