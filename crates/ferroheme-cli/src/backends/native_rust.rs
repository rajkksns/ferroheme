use super::{CallOutcome, KernelBackend};

pub struct NativeRustBackend;

impl KernelBackend for NativeRustBackend {
    fn name(&self) -> &str {
        "rust-native"
    }

    fn hemocorrode_step(
        &mut self,
        src: &[u8],
        dst: &mut [u8],
        width: u32,
        height: u32,
        tick: u32,
    ) -> Result<CallOutcome, String> {
        let digest = ferroheme_kernels::hemocorrode_step(src, dst, width, height, tick);
        Ok(CallOutcome { digest, fuel: None })
    }

    fn veinwire_scan(&mut self, stream: &[u8], report: &mut [u8]) -> Result<CallOutcome, String> {
        let digest = ferroheme_kernels::veinwire_scan(stream, report);
        Ok(CallOutcome { digest, fuel: None })
    }

    fn stenosis_route(
        &mut self,
        graph: &[u8],
        out_dist: &mut [u8],
        node_count: u32,
        src_node: u32,
    ) -> Result<CallOutcome, String> {
        let digest = ferroheme_kernels::stenosis_route(graph, out_dist, node_count, src_node);
        Ok(CallOutcome { digest, fuel: None })
    }
}
