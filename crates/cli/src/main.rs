//! The `capsella` command line program.

use std::ffi::OsString;
use std::process::ExitCode;

// The format is not frozen, so there is no release build unless the feature
// `unfinished-format` asks for one. "Release" means here that debug assertions
// are off, as in the `release` and `bench` profiles and in profiles that inherit
// them. Not caught, among others:
// - a release profile with debug assertions switched on, by a manifest, the
//   cargo configuration or the environment;
// - compiler flags, on the command line or in `RUSTFLAGS`, such as
//   `-C debug-assertions=on` or `--cfg feature="unfinished-format"`;
// - an optimised build of the dev profile, or of a profile that inherits it,
//   which keeps debug assertions;
// - a build with `--all-features`, which turns the feature on;
// - a release build of another crate alone: only this program is guarded.
//
// From oddbench-org/clatra crates/core/src/lib.rs#L9-L9 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
#[cfg(all(not(debug_assertions), not(feature = "unfinished-format")))]
compile_error!("the format is not frozen");

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("capsella {} (unfinished format)", env!("CARGO_PKG_VERSION"));
        ExitCode::SUCCESS
    } else {
        eprintln!("usage: capsella --version");
        ExitCode::from(2)
    }
}
