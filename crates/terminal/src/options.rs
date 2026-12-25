//! Command-line options of the form `--name value`.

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
    values: BTreeMap<String, String>,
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
    pub fn parse(arguments: &[String]) -> Result<Self, UsageError> {
        let mut values = BTreeMap::new();
        for pair in arguments.chunks(2) {
            let name = &pair[0];
            if !name.starts_with("--") {
                let message = format!("{name} is not an option");
                return Err(UsageError::new(message));
            }
            let Some(value) = pair.get(1) else {
                return Err(UsageError::new(format!("{name} needs a value")));
            };
            if values.insert(name.clone(), value.clone()).is_some() {
                return Err(UsageError::new(format!("{name} is given twice")));
            }
        }
        Ok(Self { values })
    }

    /// Take the value of an option.
    ///
    /// # Arguments
    /// * `name` - Name of the option, with the dashes.
    ///
    /// # Returns
    /// The value, or nothing if the option was not given.
    pub fn take_value(&mut self, name: &str) -> Option<String> {
        self.values.remove(name)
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
    /// Fails if an option is left, because nothing knows it.
    pub fn check_all_taken(&self) -> Result<(), UsageError> {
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
mod tests {
    use super::*;

    /// Parse options given as one text.
    ///
    /// # Arguments
    /// * `text` - Arguments separated by spaces.
    ///
    /// # Returns
    /// The options.
    ///
    /// # Errors
    /// Fails like `Options::parse`.
    fn parse_text(text: &str) -> Result<Options, UsageError> {
        let arguments: Vec<String> =
            text.split_whitespace().map(String::from).collect();
        Options::parse(&arguments)
    }

    /// Verify that options can be taken once and leftovers are found.
    #[test]
    fn verify_taking_options() {
        let mut options = parse_text("--rom a.rom --speed 2").unwrap();
        assert_eq!(options.take_required("--rom").unwrap(), "a.rom");
        assert!(options.take_required("--rom").is_err());
        assert!(options.check_all_taken().is_err());
        assert_eq!(options.take_value("--speed").as_deref(), Some("2"));
        assert!(options.check_all_taken().is_ok());
    }

    /// Verify that malformed command lines are rejected.
    #[test]
    fn verify_malformed_options() {
        assert!(parse_text("--rom").is_err());
        assert!(parse_text("rom a.rom").is_err());
        assert!(parse_text("--rom a --rom b").is_err());
    }
}
