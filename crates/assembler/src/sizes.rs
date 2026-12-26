//! A report about the size of routines and sections.

use std::cmp::Reverse;

use crate::names::NameKind;
use crate::program::Program;

/// Build the report.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// A table of the routines, the largest first, and one of the sections.
pub fn build_size_report(program: &Program) -> String {
    let mut routines: Vec<(&str, i32)> = program
        .names
        .iter()
        .filter(|(_, symbol)| symbol.kind == NameKind::Routine)
        .map(|(name, symbol)| (name.as_str(), symbol.size.unwrap_or(0)))
        .collect();
    routines.sort_by_key(|(name, size)| (Reverse(*size), *name));

    let mut text = String::new();
    if !routines.is_empty() {
        text += " bytes  proc\n";
        for (name, size) in routines {
            text += &format!("{size:>6}  {name}\n");
        }
    }
    for name in &program.left_out {
        text += &format!("     -  {name}, left out\n");
    }
    // Outside of all sections there is no limit worth mentioning.
    let sections = program.areas.iter().filter(|area| !area.name.is_empty());
    let mut heading = " bytes    free  section\n";
    for area in sections {
        text += heading;
        heading = "";
        text += &format!(
            "{:>6}  {:>6}  {}\n",
            area.end - area.start,
            area.limit - area.end,
            area.name
        );
    }
    text
}
