//! The Spectrum +2 as a program.

use std::process::ExitCode;

use zemu::target::platform::spectrum::model::spectrum128::SPECTRUM_PLUS2;
use zemu::target::platform::spectrum::program::run_model;

/// Run the program.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    run_model(&SPECTRUM_PLUS2)
}
