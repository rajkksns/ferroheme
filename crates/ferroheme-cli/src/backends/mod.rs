/// Unified interface across all four Ferroheme execution backends:
/// Native Rust, Native Blood (`cdylib`), Rust WebAssembly, and Blood WebAssembly.
pub mod native_blood;
pub mod native_rust;
pub mod wasm_host;

#[derive(Debug, Clone, Copy)]
pub struct CallOutcome {
    pub digest: u64,
    /// Deterministic Wasm VM fuel consumed (for `wasmi` backends), or `None` for native.
    pub fuel: Option<u64>,
}

pub trait KernelBackend {
    fn name(&self) -> &str;

    fn hemocorrode_step(
        &mut self,
        src: &[u8],
        dst: &mut [u8],
        width: u32,
        height: u32,
        tick: u32,
    ) -> Result<CallOutcome, String>;

    fn veinwire_scan(&mut self, stream: &[u8], report: &mut [u8]) -> Result<CallOutcome, String>;

    fn stenosis_route(
        &mut self,
        graph: &[u8],
        out_dist: &mut [u8],
        node_count: u32,
        src_node: u32,
    ) -> Result<CallOutcome, String>;
}
