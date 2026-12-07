//! Isolated, bounded comparison model. No compiler or summary trust boundary.
mod model;
pub use model::*;
pub mod workloads;

#[cfg(test)]
mod oracle;
