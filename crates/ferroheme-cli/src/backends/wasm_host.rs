use std::io::Write as _;
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use wasmi::{Config, Engine, Linker, Memory, Module, Store, TypedFunc};

use super::{CallOutcome, KernelBackend};

const FUEL_BUDGET: u64 = 500_000_000;

#[derive(Debug, Clone)]
pub struct WasmModuleInfo {
    pub raw_bytes: usize,
    pub gzip_bytes: usize,
    pub initial_pages: u64,
    pub imports: Vec<String>,
    pub exports: Vec<String>,
}

pub fn gzip_size(data: &[u8]) -> usize {
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    let _ = enc.write_all(data);
    enc.finish().map(|v| v.len()).unwrap_or(0)
}

/// Hosts either `ferroheme_blood.wasm` or `ferroheme_rust.wasm` inside `wasmi`
/// with deterministic fuel metering enabled.
pub struct WasmBackend {
    label: String,
    store: Store<()>,
    memory: Memory,
    alloc_fn: TypedFunc<(i32, i32), i32>,
    free_fn: TypedFunc<(i32, i32), ()>,
    hemocorrode_fn: TypedFunc<(i32, i32, i32, i32, i32, i32, i32), i64>,
    veinwire_fn: TypedFunc<(i32, i32, i32, i32), i64>,
    stenosis_fn: TypedFunc<(i32, i32, i32, i32, i32, i32), i64>,
    pub info: WasmModuleInfo,
}

impl WasmBackend {
    pub fn load(
        label: impl Into<String>,
        path: &Path,
        alloc_name: &str,
        free_name: &str,
    ) -> Result<Self, String> {
        let label = label.into();
        let bytes = std::fs::read(path)
            .map_err(|e| format!("failed to read Wasm module {}: {e}", path.display()))?;
        Self::from_bytes(label, &bytes, alloc_name, free_name)
    }

    pub fn from_bytes(
        label: impl Into<String>,
        bytes: &[u8],
        alloc_name: &str,
        free_name: &str,
    ) -> Result<Self, String> {
        let label = label.into();
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes)
            .map_err(|e| format!("[{label}] failed to compile Wasm module: {e}"))?;

        let imports: Vec<String> = module
            .imports()
            .map(|imp| format!("{}::{}", imp.module(), imp.name()))
            .collect();
        if !imports.is_empty() {
            return Err(format!(
                "[{label}] unexpected Wasm imports (expected freestanding module): {}",
                imports.join(", ")
            ));
        }
        let exports: Vec<String> = module.exports().map(|exp| exp.name().to_string()).collect();

        let mut store = Store::new(&engine, ());
        store
            .set_fuel(FUEL_BUDGET)
            .map_err(|e| format!("[{label}] failed to set initial fuel: {e}"))?;
        let linker = <Linker<()>>::new(&engine);
        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("[{label}] failed to instantiate Wasm module: {e}"))?;

        // Call `__wasm_call_ctors` once when exported (required by Blood Wasm modules).
        if let Ok(ctors) = instance.get_typed_func::<(), ()>(&store, "__wasm_call_ctors") {
            store
                .set_fuel(FUEL_BUDGET)
                .map_err(|e| format!("[{label}] fuel error: {e}"))?;
            ctors
                .call(&mut store, ())
                .map_err(|e| format!("[{label}] __wasm_call_ctors trapped: {e}"))?;
        }

        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| format!("[{label}] missing exported 'memory'"))?;
        let initial_pages = memory.size(&store);

        let alloc_fn = instance
            .get_typed_func::<(i32, i32), i32>(&store, alloc_name)
            .map_err(|e| format!("[{label}] missing allocator '{alloc_name}': {e}"))?;
        let free_fn = instance
            .get_typed_func::<(i32, i32), ()>(&store, free_name)
            .map_err(|e| format!("[{label}] missing deallocator '{free_name}': {e}"))?;
        let hemocorrode_fn = instance
            .get_typed_func::<(i32, i32, i32, i32, i32, i32, i32), i64>(
                &store,
                "fh_hemocorrode_step",
            )
            .map_err(|e| format!("[{label}] missing 'fh_hemocorrode_step': {e}"))?;
        let veinwire_fn = instance
            .get_typed_func::<(i32, i32, i32, i32), i64>(&store, "fh_veinwire_scan")
            .map_err(|e| format!("[{label}] missing 'fh_veinwire_scan': {e}"))?;
        let stenosis_fn = instance
            .get_typed_func::<(i32, i32, i32, i32, i32, i32), i64>(&store, "fh_stenosis_route")
            .map_err(|e| format!("[{label}] missing 'fh_stenosis_route': {e}"))?;

        let info = WasmModuleInfo {
            raw_bytes: bytes.len(),
            gzip_bytes: gzip_size(bytes),
            initial_pages,
            imports,
            exports,
        };

        Ok(Self {
            label,
            store,
            memory,
            alloc_fn,
            free_fn,
            hemocorrode_fn,
            veinwire_fn,
            stenosis_fn,
            info,
        })
    }

    fn alloc_buf(&mut self, len: usize) -> Result<i32, String> {
        if len == 0 {
            return Ok(0);
        }
        self.store
            .set_fuel(FUEL_BUDGET)
            .map_err(|e| format!("[{}] fuel error: {e}", self.label))?;
        let ptr = self
            .alloc_fn
            .call(&mut self.store, (len as i32, 16))
            .map_err(|e| format!("[{}] alloc({len}, 16) trapped: {e}", self.label))?;
        if ptr == 0 {
            return Err(format!("[{}] alloc({len}, 16) returned NULL", self.label));
        }
        Ok(ptr)
    }

    fn free_buf(&mut self, ptr: i32, len: usize) -> Result<(), String> {
        if ptr == 0 || len == 0 {
            return Ok(());
        }
        self.store
            .set_fuel(FUEL_BUDGET)
            .map_err(|e| format!("[{}] fuel error: {e}", self.label))?;
        self.free_fn
            .call(&mut self.store, (ptr, len as i32))
            .map_err(|e| format!("[{}] free({ptr}, {len}) trapped: {e}", self.label))
    }

    fn with_buffers<F>(&mut self, src: &[u8], dst: &mut [u8], f: F) -> Result<CallOutcome, String>
    where
        F: FnOnce(&mut Self, i32, i32, i32, i32) -> Result<i64, String>,
    {
        let src_ptr = self.alloc_buf(src.len())?;
        let dst_ptr = self.alloc_buf(dst.len())?;

        if !src.is_empty() {
            self.memory
                .write(&mut self.store, src_ptr as u32 as usize, src)
                .map_err(|e| format!("[{}] memory write src failed: {e}", self.label))?;
        }
        if !dst.is_empty() {
            self.memory
                .write(&mut self.store, dst_ptr as u32 as usize, dst)
                .map_err(|e| format!("[{}] memory write dst failed: {e}", self.label))?;
        }

        self.store
            .set_fuel(FUEL_BUDGET)
            .map_err(|e| format!("[{}] fuel error: {e}", self.label))?;
        let call_res = f(self, src_ptr, src.len() as i32, dst_ptr, dst.len() as i32);
        let remaining = self.store.get_fuel().unwrap_or(FUEL_BUDGET);
        let fuel_used = FUEL_BUDGET.saturating_sub(remaining);

        let digest_i64 = match call_res {
            Ok(v) => v,
            Err(err) => {
                let _ = self.free_buf(dst_ptr, dst.len());
                let _ = self.free_buf(src_ptr, src.len());
                return Err(err);
            }
        };

        if !dst.is_empty() {
            self.memory
                .read(&self.store, dst_ptr as u32 as usize, dst)
                .map_err(|e| format!("[{}] memory read dst failed: {e}", self.label))?;
        }

        self.free_buf(dst_ptr, dst.len())?;
        self.free_buf(src_ptr, src.len())?;

        Ok(CallOutcome {
            digest: digest_i64 as u64,
            fuel: Some(fuel_used),
        })
    }
}

impl KernelBackend for WasmBackend {
    fn name(&self) -> &str {
        &self.label
    }

    fn hemocorrode_step(
        &mut self,
        src: &[u8],
        dst: &mut [u8],
        width: u32,
        height: u32,
        tick: u32,
    ) -> Result<CallOutcome, String> {
        self.with_buffers(src, dst, |this, sp, sl, dp, dl| {
            this.hemocorrode_fn
                .call(
                    &mut this.store,
                    (sp, sl, dp, dl, width as i32, height as i32, tick as i32),
                )
                .map_err(|e| format!("[{}] fh_hemocorrode_step trapped: {e}", this.label))
        })
    }

    fn veinwire_scan(&mut self, stream: &[u8], report: &mut [u8]) -> Result<CallOutcome, String> {
        self.with_buffers(stream, report, |this, sp, sl, dp, dl| {
            this.veinwire_fn
                .call(&mut this.store, (sp, sl, dp, dl))
                .map_err(|e| format!("[{}] fh_veinwire_scan trapped: {e}", this.label))
        })
    }

    fn stenosis_route(
        &mut self,
        graph: &[u8],
        out_dist: &mut [u8],
        node_count: u32,
        src_node: u32,
    ) -> Result<CallOutcome, String> {
        self.with_buffers(graph, out_dist, |this, sp, sl, dp, dl| {
            this.stenosis_fn
                .call(
                    &mut this.store,
                    (sp, sl, dp, dl, node_count as i32, src_node as i32),
                )
                .map_err(|e| format!("[{}] fh_stenosis_route trapped: {e}", this.label))
        })
    }
}
