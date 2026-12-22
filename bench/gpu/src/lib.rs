//! GPU kernels written by `ruchy replace --ptx`, as PTX text.

#[path = "../../kernels/cases.rs"]
pub mod cases;
#[path = "../../kernels/fold.rs"]
pub mod fold;
#[path = "../../kernels/dot_gpu.rs"]
pub mod kernels;

use trueno_gpu::ptx::{PtxKernel, PtxModule};

/// The PTX text of some kernels.
fn text(kernels: Vec<PtxKernel>) -> String {
    let module = PtxModule::new()
        .version(8, 0)
        .target("sm_89")
        .address_size(64);
    let module = kernels.into_iter().fold(module, PtxModule::add_kernel);
    module.emit()
}

/// The kernels of the dot product: `dot.ptx`.
pub fn dot() -> String {
    text(vec![kernels::dot_lane(), kernels::dot_group()])
}

/// The kernels for the test of the writer: `cases.ptx`.
pub fn all_cases() -> String {
    text(vec![
        cases::whole(),
        cases::divide(),
        cases::floats(),
        cases::largest(),
        cases::summed(),
        cases::matched(),
        cases::needs(),
        cases::rows(),
        cases::nested(),
    ])
}
