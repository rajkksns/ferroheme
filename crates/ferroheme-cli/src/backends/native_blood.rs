use std::ffi::{CStr, c_char};
use std::path::Path;

use libloading::{Library, Symbol};

use super::{CallOutcome, KernelBackend};

type HemocorrodeFn = unsafe extern "C" fn(*const u8, usize, *mut u8, usize, u32, u32, u32) -> u64;
type VeinwireFn = unsafe extern "C" fn(*const u8, usize, *mut u8, usize) -> u64;
type StenosisFn = unsafe extern "C" fn(*const u8, usize, *mut u8, usize, u32, u32) -> u64;
type LastTrapCodeFn = unsafe extern "C" fn() -> i32;
type LastTrapMsgFn = unsafe extern "C" fn() -> *const c_char;

/// Dynamically loads `artifacts/libferroheme_blood.so` via Blood's emitted C ABI
/// and verifies `blood_last_trap_code() == 0` after every kernel call.
pub struct NativeBloodBackend {
    // Keep the loaded shared object alive for as long as the function pointers are held.
    _lib: Library,
    hemocorrode_fn: HemocorrodeFn,
    veinwire_fn: VeinwireFn,
    stenosis_fn: StenosisFn,
    last_trap_code_fn: LastTrapCodeFn,
    last_trap_msg_fn: LastTrapMsgFn,
}

impl NativeBloodBackend {
    pub fn load(path: &Path) -> Result<Self, String> {
        let lib = unsafe { Library::new(path) }
            .map_err(|e| format!("failed to load Blood cdylib {}: {e}", path.display()))?;

        let hemocorrode_fn = unsafe {
            let sym: Symbol<HemocorrodeFn> = lib
                .get(b"fh_hemocorrode_step")
                .map_err(|e| format!("missing fh_hemocorrode_step: {e}"))?;
            *sym
        };
        let veinwire_fn = unsafe {
            let sym: Symbol<VeinwireFn> = lib
                .get(b"fh_veinwire_scan")
                .map_err(|e| format!("missing fh_veinwire_scan: {e}"))?;
            *sym
        };
        let stenosis_fn = unsafe {
            let sym: Symbol<StenosisFn> = lib
                .get(b"fh_stenosis_route")
                .map_err(|e| format!("missing fh_stenosis_route: {e}"))?;
            *sym
        };
        let last_trap_code_fn = unsafe {
            let sym: Symbol<LastTrapCodeFn> = lib
                .get(b"blood_last_trap_code")
                .map_err(|e| format!("missing blood_last_trap_code: {e}"))?;
            *sym
        };
        let last_trap_msg_fn = unsafe {
            let sym: Symbol<LastTrapMsgFn> = lib
                .get(b"blood_last_trap_msg")
                .map_err(|e| format!("missing blood_last_trap_msg: {e}"))?;
            *sym
        };

        Ok(Self {
            _lib: lib,
            hemocorrode_fn,
            veinwire_fn,
            stenosis_fn,
            last_trap_code_fn,
            last_trap_msg_fn,
        })
    }

    fn check_trap(&self) -> Result<(), String> {
        let code = unsafe { (self.last_trap_code_fn)() };
        if code == 0 {
            return Ok(());
        }
        let msg = unsafe {
            let ptr = (self.last_trap_msg_fn)();
            if ptr.is_null() {
                "unknown Blood trap".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };
        Err(format!("Blood trap (code {code}): {msg}"))
    }
}

impl KernelBackend for NativeBloodBackend {
    fn name(&self) -> &str {
        "blood-native"
    }

    fn hemocorrode_step(
        &mut self,
        src: &[u8],
        dst: &mut [u8],
        width: u32,
        height: u32,
        tick: u32,
    ) -> Result<CallOutcome, String> {
        let digest = unsafe {
            (self.hemocorrode_fn)(
                src.as_ptr(),
                src.len(),
                dst.as_mut_ptr(),
                dst.len(),
                width,
                height,
                tick,
            )
        };
        self.check_trap()?;
        Ok(CallOutcome { digest, fuel: None })
    }

    fn veinwire_scan(&mut self, stream: &[u8], report: &mut [u8]) -> Result<CallOutcome, String> {
        let digest = unsafe {
            (self.veinwire_fn)(
                stream.as_ptr(),
                stream.len(),
                report.as_mut_ptr(),
                report.len(),
            )
        };
        self.check_trap()?;
        Ok(CallOutcome { digest, fuel: None })
    }

    fn stenosis_route(
        &mut self,
        graph: &[u8],
        out_dist: &mut [u8],
        node_count: u32,
        src_node: u32,
    ) -> Result<CallOutcome, String> {
        let digest = unsafe {
            (self.stenosis_fn)(
                graph.as_ptr(),
                graph.len(),
                out_dist.as_mut_ptr(),
                out_dist.len(),
                node_count,
                src_node,
            )
        };
        self.check_trap()?;
        Ok(CallOutcome { digest, fuel: None })
    }
}
