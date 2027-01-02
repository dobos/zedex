//! The table of all variables that are not stored with the program.
//!
//! A variable in an `extern` section only has an address. What is there after
//! the computer was switched on is random. The table says which memory has to
//! be cleared, and where the start values of the rest are. To have few rows,
//! all variables of the same kind stand behind each other:
//!
//! ```text
//! [section(RAM)] u8 lives = 3;     section RAM:   score, field     cleared
//! [section(RAM)] u16 score;                       lives, level     copied
//! [section(RAM)] u8[100] field;
//! [section(RAM)] u8 level = 1;
//!
//! MEMORY_TABLE:           target   source                size
//!                         &score   0                     102
//!                         &lives   &MEMORY_TABLE.lives   2
//!                         0        0                     0
//! MEMORY_TABLE.lives:     3, 1
//! ```
//!
//! A variable with a fixed address has a row of its own. The last row has the
//! size 0. The program cannot know how many there are, because the checker is
//! ready before this is found.
//!
//! The number of rows and all sizes are known here, and a row always has the
//! same size. So the addresses in the table change nothing about where
//! something is, and the assembler fills them in like all others.
//!
//! The declaration is in the library, and nothing else is known about it here
//! than the name and the three fields of a row:
//!
//! ```text
//! extern const memory_block[] MEMORY_TABLE;
//! ```
//!
//! With `[at]` in front, it is the table of another program, such as a ROM, and
//! nothing is made. The same if no function or variable uses it. Then the order
//! of the source stays.

use super::Gap;
use crate::checker::checked::CheckedVariable;
use crate::intermediate::{
    ADDRESS_TYPE, AssemblyPart, Data, DataKind, DataPart, Function, Location,
    MemoryBlock, Section, StepKind,
};

/// The name of the table.
const MEMORY_TABLE: &str = "MEMORY_TABLE";

/// Check whether a variable is the table of this program.
///
/// # Arguments
/// * `variable` - A variable outside of functions.
///
/// # Returns
/// True if the source only declares it, and does not know its address.
pub(super) fn is_memory_table(variable: &CheckedVariable) -> bool {
    variable.is_external
        && variable.name == MEMORY_TABLE
        && variable.location.get_address().is_none()
}

/// Check whether something uses the table.
///
/// # Arguments
/// * `data` - Data with their start values.
/// * `functions` - Functions.
///
/// # Returns
/// True if at least one of them has its address.
pub(super) fn is_table_used(
    data: &[Result<Data, Gap>],
    functions: &[Result<Function, Gap>],
) -> bool {
    let mut parts = data.iter().flatten().flat_map(|data| &data.parts);
    let is_named =
        parts.any(|parts| parts.iter().any(|p| p.has_name(MEMORY_TABLE)));
    is_named || functions.iter().flatten().any(has_table)
}

/// Check whether a function uses the table, in ZC or in assembly.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// True if it does.
fn has_table(function: &Function) -> bool {
    let mut items = function.items.iter();
    let mut steps = function.blocks.iter().flat_map(|block| &block.steps);
    items.any(|item| !item.is_local && item.name == MEMORY_TABLE)
        || steps.any(|step| match &step.kind {
            StepKind::Assembly(assembly) => assembly.parts.iter().any(|part| {
                matches!(part, AssemblyPart::Address(name)
                        if name == MEMORY_TABLE)
            }),
            _ => false,
        })
}

/// Add the table and the values to which it points.
///
/// # Arguments
/// * `data` - All data of the program. The new ones are added.
/// * `sections` - All sections.
/// * `location` - Where the new ones belong.
///
/// # Returns
/// The blocks in the order of the table.
pub(super) fn add_memory_table(
    data: &mut Vec<Result<Data, Gap>>,
    sections: &[Section],
    location: &Location,
) -> Vec<MemoryBlock> {
    let mut blocks = vec![];
    let mut rows = vec![];
    let mut all_values = vec![];
    for section in sections.iter().filter(|section| section.is_external) {
        for variables in collect_groups(data, &section.name) {
            let first = &variables[0].name;
            let size = variables.iter().map(|data| data.size).sum();
            let values = variables[0].has_start_value().then(|| {
                let parts = variables.iter().flat_map(|data| &data.parts);
                Data {
                    name: format!("{MEMORY_TABLE}.{first}"),
                    size,
                    location: location.clone(),
                    kind: DataKind::Constant,
                    parts: Some(parts.flatten().cloned().collect()),
                }
            });
            let source = match &values {
                Some(values) => DataPart::Address(values.name.clone(), 0),
                None => DataPart::Number(ADDRESS_TYPE, 0),
            };
            rows.push(DataPart::Address(first.clone(), 0));
            rows.push(source);
            rows.push(DataPart::Number(ADDRESS_TYPE, size));
            let names = variables.iter().map(|data| data.name.clone());
            blocks.push(MemoryBlock {
                section: section.name.clone(),
                variables: names.collect(),
                size,
                values: values.as_ref().map(|values| values.name.clone()),
            });
            all_values.extend(values);
        }
    }
    // The last row.
    rows.extend([0; 3].map(|number| DataPart::Number(ADDRESS_TYPE, number)));
    data.push(Ok(Data {
        name: MEMORY_TABLE.to_string(),
        size: rows.len() as i64 * ADDRESS_TYPE.get_size(),
        location: location.clone(),
        kind: DataKind::Constant,
        parts: Some(rows),
    }));
    data.extend(all_values.into_iter().map(Ok));
    blocks
}

/// Group the variables of an `extern` section.
///
/// # Arguments
/// * `data` - All data of the program.
/// * `section` - The name of the section.
///
/// # Returns
/// Those that are 0, those with values, and each with a fixed address. No group
/// is empty.
fn collect_groups<'a>(
    data: &'a [Result<Data, Gap>],
    section: &str,
) -> Vec<Vec<&'a Data>> {
    let data = data.iter().flatten().filter(|data| {
        data.kind == DataKind::Variable
            && data.location.get_section() == Some(section)
    });
    let (free, fixed): (Vec<_>, Vec<_>) =
        data.partition(|data| data.location.get_address().is_none());
    let (copied, cleared): (Vec<_>, Vec<_>) =
        free.into_iter().partition(|data| data.has_start_value());
    let mut groups = vec![cleared, copied];
    groups.extend(fixed.into_iter().map(|data| vec![data]));
    groups.retain(|group| !group.is_empty());
    groups
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_memory_table.rs"]
mod tests;
