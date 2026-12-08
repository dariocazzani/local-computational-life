//! bff-core: a faithful Rust reimplementation of the "Computational Life"
//! (arXiv 2406.19108) BFF substrate, aligned bit-for-bit with the official
//! C++/CUDA reference `paradigms-of-intelligence/cubff`.

pub mod lang;
pub mod metrics;
pub mod rng;
pub mod soup;
pub mod spatial;
pub mod subleq;
pub mod trace;

pub use lang::{evaluate, Op, OPS, PROG_LEN, STEP_BUDGET, TAPE_LEN};
pub use metrics::Metrics;
pub use soup::{Config, Soup, DEFAULT_MUTATION_PROB};
pub use spatial::{SpatialConfig, SpatialSoup};
pub use subleq::evaluate_subleq4;
pub use trace::pack as pack_token;
