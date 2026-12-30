use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use ferroheme_kernels::fnv1a_64;

use crate::backends::KernelBackend;
use crate::backends::native_rust::NativeRustBackend;
use crate::backends::wasm_host::WasmBackend;
use crate::workloads::{generate_graph, generate_grid, generate_telemetry_stream};

/// Resolves the `blood` compiler binary across `BLOOD_BIN`, `PATH`, `~/.blood/bin`, and `~/.local/blood`.
pub fn resolve_blood_bin() -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("BLOOD_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Ok(out) = Command::new("which").arg("blood").output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Ok(PathBuf::from(s));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for rel in [".blood/bin/blood", ".local/blood/blood"] {
            let candidate = Path::new(&home).join(rel);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err("could not locate 'blood' binary (set BLOOD_BIN or add ~/.blood/bin to PATH)".to_string())
}

fn rebuild_and_swap(blood_bin: &Path, root: &Path) -> Result<(WasmBackend, Duration, Duration), String> {
    let blood_dir = root.join("blood");
    let wasm_out = root.join("artifacts").join("ferroheme_blood.wasm");

    let check_start = Instant::now();
    let check_status = Command::new(blood_bin)
        .current_dir(&blood_dir)
        .arg("check")
        .status()
        .map_err(|e| format!("failed to run blood check: {e}"))?;
    let check_time = check_start.elapsed();
    if !check_status.success() {
        return Err("blood check failed".to_string());
    }

    let build_start = Instant::now();
    let build_status = Command::new(blood_bin)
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
        .arg(&wasm_out)
        .status()
        .map_err(|e| format!("failed to run blood build: {e}"))?;
    let build_time = build_start.elapsed();
    if !build_status.success() {
        return Err("blood build (wasm32) failed".to_string());
    }

    let host = WasmBackend::load("blood-wasm", &wasm_out, "blood_alloc", "blood_free")?;
    Ok((host, check_time, build_time))
}

fn smoke_verify(wasm: &mut WasmBackend) -> Result<(), String> {
    let mut rust = NativeRustBackend;

    let grid = generate_grid(24, 12, 42);
    let mut r_dst = vec![0u8; grid.len()];
    let mut w_dst = vec![0u8; grid.len()];
    let r1 = rust.hemocorrode_step(&grid, &mut r_dst, 24, 12, 0)?;
    let w1 = wasm.hemocorrode_step(&grid, &mut w_dst, 24, 12, 0)?;
    if r1.digest != w1.digest || r_dst != w_dst {
        return Err(format!(
            "hemocorrode parity mismatch: rust={:#018x} blood-wasm={:#018x}",
            r1.digest, w1.digest
        ));
    }

    let stream = generate_telemetry_stream(32, 42);
    let mut r_rep = [0u8; 64];
    let mut w_rep = [0u8; 64];
    let r2 = rust.veinwire_scan(&stream, &mut r_rep)?;
    let w2 = wasm.veinwire_scan(&stream, &mut w_rep)?;
    if r2.digest != w2.digest || r_rep != w_rep {
        return Err(format!(
            "veinwire parity mismatch: rust={:#018x} blood-wasm={:#018x}",
            r2.digest, w2.digest
        ));
    }

    let graph = generate_graph(32, 120, 42);
    let mut r_out = vec![0u8; 32 * 4];
    let mut w_out = vec![0u8; 32 * 4];
    let r3 = rust.stenosis_route(&graph, &mut r_out, 32, 0)?;
    let w3 = wasm.stenosis_route(&graph, &mut w_out, 32, 0)?;
    if r3.digest != w3.digest || r_out != w_out {
        return Err(format!(
            "stenosis parity mismatch: rust={:#018x} blood-wasm={:#018x}",
            r3.digest, w3.digest
        ));
    }

    println!(
        "  smoke parity OK | digests: hemocorrode={:#010x} veinwire={:#010x} stenosis={:#010x}",
        w1.digest >> 32,
        w2.digest >> 32,
        w3.digest >> 32
    );
    Ok(())
}

pub fn run_watch(root: &Path, once: bool) -> Result<(), String> {
    let blood_bin = resolve_blood_bin()?;
    let src_file = root.join("blood").join("ferroheme_blood.blood");
    if !src_file.is_file() {
        return Err(format!("missing Blood source file: {}", src_file.display()));
    }

    let run_cycle = |tag: &str| -> Result<(), String> {
        let (mut host, check_dt, build_dt) = rebuild_and_swap(&blood_bin, root)?;
        println!(
            "[{tag}] hot-swapped ferroheme_blood.wasm ({} B raw, {} B gzip) | check {:.1} ms | wasm build {:.1} ms",
            host.info.raw_bytes,
            host.info.gzip_bytes,
            check_dt.as_secs_f64() * 1000.0,
            build_dt.as_secs_f64() * 1000.0,
        );
        smoke_verify(&mut host)
    };

    run_cycle("reload #1")?;
    if once {
        return Ok(());
    }

    let mut last_hash = fnv1a_64(&std::fs::read(&src_file).map_err(|e| e.to_string())?);
    let mut count = 1u64;
    println!("watching {} (Ctrl-C to stop)...", src_file.display());
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let Ok(bytes) = std::fs::read(&src_file) else {
            continue;
        };
        let hash = fnv1a_64(&bytes);
        if hash != last_hash {
            last_hash = hash;
            count += 1;
            let tag = format!("reload #{count}");
            if let Err(err) = run_cycle(&tag) {
                eprintln!("[{tag}] ERROR: {err}");
            }
        }
    }
}
