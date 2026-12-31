//! The 48K Spectrum as a program.

use std::process::ExitCode;

use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use zemu::target::platform::spectrum::program::run_model;

/// Run the program.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    run_model(&SPECTRUM_48)
}
