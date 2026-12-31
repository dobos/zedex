//! The speed at which a machine runs.

use std::time::{Duration, Instant};

use zedex::shell::options::{Options, UsageError};

/// Delay after which the machine gives up catching up with real time.
const LONGEST_DELAY: Duration = Duration::from_millis(100);

/// A speed tells how fast a machine runs. The results are the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// As fast as the real machine.
    Real,
    /// As fast as possible.
    Full,
}

impl Speed {
    /// Take the speed from the options.
    ///
    /// # Arguments
    /// * `options` - Options that may contain `--speed`.
    ///
    /// # Returns
    /// The speed, or nothing if none was given.
    ///
    /// # Errors
    /// Fails if the value is wrong.
    pub fn take_from(
        options: &mut Options,
    ) -> Result<Option<Self>, UsageError> {
        match options.take_value("--speed").as_deref() {
            None => Ok(None),
            Some("real") => Ok(Some(Self::Real)),
            Some("full") => Ok(Some(Self::Full)),
            Some(other) => {
                let message = format!("--speed is real or full, not {other}");
                Err(UsageError::new(message))
            }
        }
    }
}

/// A pacer finds out how long a machine must wait to run at real speed.
pub struct Pacer {
    clock_rate: f64,
    /// A time of the machine and the time of the host that belongs to it.
    reference: Option<(u64, Instant)>,
}

impl Pacer {
    /// Create a pacer.
    ///
    /// # Arguments
    /// * `clock_rate` - T-states per second.
    ///
    /// # Returns
    /// The new pacer.
    pub fn new(clock_rate: u32) -> Self {
        Self {
            clock_rate: f64::from(clock_rate),
            reference: None,
        }
    }

    /// Compute how long to wait.
    ///
    /// # Arguments
    /// * `clock` - Time of the machine in T-states.
    /// * `now` - Time of the host.
    ///
    /// # Returns
    /// The delay. Zero if the machine is late.
    ///
    /// # Details
    /// Small delays are made up for. After a long one, such as a pause in
    /// the debugger, the machine goes on at normal speed.
    pub fn compute_delay(&mut self, clock: u64, now: Instant) -> Duration {
        let (start_clock, start) = *self.reference.get_or_insert((clock, now));
        let seconds = (clock - start_clock) as f64 / self.clock_rate;
        let target = start + Duration::from_secs_f64(seconds);
        if now.saturating_duration_since(target) > LONGEST_DELAY {
            self.reference = Some((clock, now));
        }
        target.saturating_duration_since(now)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/host/test_speed.rs"]
mod tests;
