//! Liveness: which values are needed at the same time.
//!
//! A value is *needed* from the step that writes it to the last step that
//! reads it. Two variables that are never needed at the same time can have the
//! same place. For `return (a + b) ^ (c + d) ^ e`:
//!
//! ```text
//!                   needed behind the step
//! t1 = a + b        t1
//! t2 = c + d        t1, t2       t1 is still needed, so t2 is elsewhere
//! t3 = t1 ^ t2      t3           t1 and t2 are free again
//! t4 = t3 ^ e       t4           so t3 and t4 can both be where t1 was
//! return t4
//! ```
//!
//! This is found by going through each block backwards. A step that writes a
//! variable ends its need, because the old value is lost. A step that reads
//! it begins it. What is needed at the end of a block is what the next blocks
//! need at their beginning. In a loop, a block comes before itself, so all is
//! repeated until nothing changes.
//!
//! Two variables are *in conflict* if one is written while the other is
//! needed. Nothing else has to be looked at: if both are needed somewhere, the
//! later one was written while the other was needed already.
//!
//! This is textbook knowledge, known as *liveness analysis* and the
//! *interference graph*. The optimizer will use it for registers, too.

use std::collections::BTreeSet;

use crate::intermediate::{
    Calculation, Call, CallArgument, Called, End, Function, Parameter, Step,
    StepKind, Value,
};

/// Variables, by their places on the list of the function.
type VariableSet = BTreeSet<usize>;

/// Find the variables that cannot share a place.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// For each variable those with which it is in conflict.
pub fn find_conflicts(function: &Function) -> Vec<VariableSet> {
    let mut conflicts = vec![VariableSet::new(); function.variables.len()];
    let mut add_written = |written: &[usize], needed: &VariableSet| {
        for variable in written {
            // What is written together does not fit into one place, either.
            for other in needed.iter().chain(written) {
                if other != variable {
                    conflicts[*variable].insert(*other);
                    conflicts[*other].insert(*variable);
                }
            }
        }
    };
    let starts = find_needed_starts(function);
    for (index, block) in function.blocks.iter().enumerate() {
        let mut needed = find_needed_end(&block.end, &starts);
        for step in block.steps.iter().rev() {
            let written = list_written(function, step);
            add_written(&written, &needed);
            handle_step(function, step, &written, &mut needed);
        }
        if index == 0 {
            // The caller has written the arguments, all at once.
            add_written(&list_arguments(function), &needed);
        }
    }
    conflicts
}

/// Find what each block needs at its beginning.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The variables for each block.
fn find_needed_starts(function: &Function) -> Vec<VariableSet> {
    let mut starts = vec![VariableSet::new(); function.blocks.len()];
    loop {
        let mut has_changed = false;
        // Backwards, so that most blocks come behind those that follow them.
        for (index, block) in function.blocks.iter().enumerate().rev() {
            let mut needed = find_needed_end(&block.end, &starts);
            for step in block.steps.iter().rev() {
                let written = list_written(function, step);
                handle_step(function, step, &written, &mut needed);
            }
            if needed != starts[index] {
                starts[index] = needed;
                has_changed = true;
            }
        }
        if !has_changed {
            return starts;
        }
    }
}

/// Find what is needed behind the last step of a block.
///
/// # Arguments
/// * `end` - How the block goes on.
/// * `starts` - What each block needs at its beginning.
///
/// # Returns
/// The variables.
fn find_needed_end(end: &End, starts: &[VariableSet]) -> VariableSet {
    let targets = end.list_targets().into_iter();
    let mut needed: VariableSet = targets
        .flat_map(|target| &starts[target])
        .copied()
        .collect();
    let values = match end {
        End::Return(values) => values.clone(),
        End::Branch(comparison, ..) => vec![comparison.left, comparison.right],
        End::Switch(value, ..) => vec![*value],
        End::Jump(_) | End::Nowhere => vec![],
    };
    needed.extend(values.into_iter().filter_map(get_variable));
    needed
}

/// Go from behind a step to the place in front of it.
///
/// # Arguments
/// * `function` - The function.
/// * `step` - The step.
/// * `written` - What it writes.
/// * `needed` - What is needed behind it, and then in front of it.
fn handle_step(
    function: &Function,
    step: &Step,
    written: &[usize],
    needed: &mut VariableSet,
) {
    // An `asm` block only may write, so the old value can still be needed.
    if !matches!(step.kind, StepKind::Assembly(..)) {
        needed.retain(|variable| !written.contains(variable));
    }
    needed.extend(list_read(function, step));
}

/// List the variables that have a value when the function begins.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The variables.
fn list_arguments(function: &Function) -> Vec<usize> {
    let parameters = function.parameters.iter();
    let arguments = parameters.filter_map(|parameter| match parameter {
        Parameter::Input(variable) | Parameter::ResultAddress(variable) => {
            Some(*variable)
        }
        Parameter::Output(_) | Parameter::Bytes(_) => None,
    });
    arguments.collect()
}

/// List the variables that a step writes.
///
/// # Arguments
/// * `function` - The function.
/// * `step` - The step.
///
/// # Returns
/// The variables. For `asm`, all that the source has, because nobody
/// understands its text.
fn list_written(function: &Function, step: &Step) -> Vec<usize> {
    match &step.kind {
        StepKind::Calculate(target, _) => vec![*target],
        StepKind::Call(Call { results, .. })
        | StepKind::String(_, _, results) => {
            results.iter().flatten().copied().collect()
        }
        StepKind::Store(..)
        | StepKind::Copy(..)
        | StepKind::CopyString(..)
        | StepKind::Callback(..)
        | StepKind::Clear(..) => vec![],
        StepKind::Assembly(..) => list_named(function),
    }
}

/// List the variables that a step reads.
///
/// # Arguments
/// * `function` - The function.
/// * `step` - The step.
///
/// # Returns
/// The variables. For `asm`, all that the source has.
fn list_read(function: &Function, step: &Step) -> Vec<usize> {
    let values = match &step.kind {
        StepKind::Calculate(_, calculation) => match *calculation {
            Calculation::Copy(value)
            | Calculation::Convert(value)
            | Calculation::Unary(_, value)
            | Calculation::Load(value) => vec![value],
            Calculation::Binary(_, _, left, right) => vec![left, right],
        },
        StepKind::Store(_, address, value) => vec![*address, *value],
        StepKind::Copy(_, target, source) => vec![*target, *source],
        StepKind::CopyString(_, left, target, source) => {
            vec![*left, *target, *source]
        }
        StepKind::Clear(_, address) => vec![*address],
        StepKind::Callback(_, address, value) => vec![*address, *value],
        StepKind::String(_, values, _) => values.clone(),
        StepKind::Call(call) => {
            let arguments = call.arguments.iter();
            let mut values: Vec<_> = arguments
                .map(|argument| match argument {
                    CallArgument::Value(value)
                    | CallArgument::Bytes(_, value) => *value,
                })
                .collect();
            if let Called::Pointer(address) = call.function {
                values.push(address);
            }
            values
        }
        StepKind::Assembly(..) => return list_named(function),
    };
    values.into_iter().filter_map(get_variable).collect()
}

/// List the variables that the source has.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// All except for temporary ones.
fn list_named(function: &Function) -> Vec<usize> {
    let variables = function.variables.iter().enumerate();
    let named = variables.filter(|(_, variable)| !variable.is_temporary);
    named.map(|(index, _)| index).collect()
}

/// Get the variable that a value is.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// Its place on the list, or nothing for a number or an address.
fn get_variable(value: Value) -> Option<usize> {
    match value {
        Value::Variable(variable) => Some(variable),
        Value::Constant(_) | Value::Address(..) => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_liveness.rs"]
mod tests;
