//! The Spectrum +3 as a program.

use std::process::ExitCode;

use zemu::target::platform::spectrum::model::spectrum_plus3::SPECTRUM_PLUS3;
use zemu::target::platform::spectrum::program::run_model;

/// Run the program.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    run_model(&SPECTRUM_PLUS3)
}
