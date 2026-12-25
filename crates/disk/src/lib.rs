//! Writing files without loss.

mod real;

pub use real::{Disk, Lock, NodeKind, RealDisk, none_failed_since};

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;
