//! Command-line options of the form `--name value`, some with several values.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::process::ExitCode;

/// A usage error reports a mistake on the command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageError {
    message: String,
}

impl UsageError {
    /// Create a usage error.
    ///
    /// # Arguments
    /// * `message` - What is wrong.
    ///
    /// # Returns
    /// The new error.
    pub fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for UsageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for UsageError {}

/// A set of options holds the options that nobody has used yet.
///
/// The driver and the machines each take the options they know. Any that are
/// left at the end are mistakes.
#[derive(Debug)]
pub struct Options {
    /// At least one value for each name.
    values: BTreeMap<String, Vec<String>>,
    /// The second value of an option that has only one, with its name.
    surplus: Option<(String, String)>,
}

impl Options {
    /// Parse the command line.
    ///
    /// # Arguments
    /// * `arguments` - Arguments without the program name.
    ///
    /// # Returns
    /// The options.
    ///
    /// # Errors
    /// Fails if an option has no value or is given twice.
    ///
    /// # Details
    /// An option gets everything up to the next one, so a value cannot begin
    /// with `--`. Whether it may have several, is known when it is taken.
    pub fn parse(arguments: &[String]) -> Result<Self, UsageError> {
        let mut options = Self {
            values: BTreeMap::new(),
            surplus: None,
        };
        let mut rest = arguments;
        while let [name, others @ ..] = rest {
            if !name.starts_with("--") {
                let message = format!("{name} is not an option");
                return Err(UsageError::new(message));
            }
            let is_option = |text: &String| text.starts_with("--");
            let count = others.iter().position(is_option);
            let (values, next) = others.split_at(count.unwrap_or(others.len()));
            if values.is_empty() {
                return Err(UsageError::new(format!("{name} needs a value")));
            }
            let earlier = options.values.insert(name.clone(), values.to_vec());
            if earlier.is_some() {
                return Err(UsageError::new(format!("{name} is given twice")));
            }
            rest = next;
        }
        Ok(options)
    }

    /// Take all values of an option that can have several.
    ///
    /// # Arguments
    /// * `name` - Name of the option, with the dashes.
    ///
    /// # Returns
    /// The values in their order. Empty if the option was not given.
    pub fn take_values(&mut self, name: &str) -> Vec<String> {
        self.values.remove(name).unwrap_or_default()
    }

    /// Take the value of an option.
    ///
    /// # Arguments
    /// * `name` - Name of the option, with the dashes.
    ///
    /// # Returns
    /// The value, or nothing if the option was not given.
    ///
    /// # Details
    /// If there are more values, `check_all_taken` reports the second one.
    pub fn take_value(&mut self, name: &str) -> Option<String> {
        let mut values = self.take_values(name).into_iter();
        let value = values.next();
        if let Some(second) = values.next() {
            self.surplus = Some((name.to_string(), second));
        }
        value
    }

    /// Take the value of an option that must be present.
    ///
    /// # Arguments
    /// * `name` - Name of the option, with the dashes.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if the option was not given.
    pub fn take_required(&mut self, name: &str) -> Result<String, UsageError> {
        self.take_value(name)
            .ok_or_else(|| UsageError::new(format!("{name} is missing")))
    }

    /// Check that every option has been taken.
    ///
    /// # Errors
    /// Fails if an option is left, because nothing knows it, or if one has too
    /// many values.
    pub fn check_all_taken(&self) -> Result<(), UsageError> {
        if let Some((name, value)) = &self.surplus {
            let message =
                format!("{name} takes one value, but {value} follows");
            return Err(UsageError::new(message));
        }
        match self.values.keys().next() {
            Some(name) => {
                Err(UsageError::new(format!("unknown option {name}")))
            }
            None => Ok(()),
        }
    }
}

/// Print an error of a program and choose its exit status.
///
/// # Arguments
/// * `name` - Name of the program.
/// * `error` - What went wrong.
///
/// # Returns
/// 2 for a mistake on the command line, otherwise 1.
pub fn report_error(name: &str, error: &(dyn Error + 'static)) -> ExitCode {
    eprintln!("{name}: {error}");
    if error.is::<UsageError>() {
        eprintln!("Try {name} --help.");
        return ExitCode::from(2);
    }
    ExitCode::FAILURE
}

#[cfg(test)]
#[path = "../../tests/unit/shell/test_options.rs"]
mod tests;
