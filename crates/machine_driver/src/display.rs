//! The live display of a running machine, and its keyboard.

use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use emulator::machine::Machine;
use web_display::WebDisplay;

use crate::key_player::KeyPlayer;
use crate::options::{Options, UsageError};

/// TCP port of the web page if none is given.
const DEFAULT_PORT: u16 = 8048;
/// Shortest time between two frames, for a machine that runs at full speed.
/// It is less than the 20 ms between the frames of a real machine.
const SHORTEST_INTERVAL: Duration = Duration::from_millis(10);

/// Take the port of the live display from the options.
///
/// # Arguments
/// * `options` - Options that may contain `--display` and `--display-port`.
///
/// # Returns
/// The port, or nothing if no display is wanted.
///
/// # Errors
/// Fails if a value is wrong.
pub fn take_display_port(
    options: &mut Options,
) -> Result<Option<u16>, UsageError> {
    let display = options.take_value("--display");
    let port = options.take_value("--display-port");
    match (display.as_deref(), port) {
        (None, None) => Ok(None),
        (None, Some(_)) => {
            let message = "--display-port needs --display web";
            Err(UsageError::new(message.to_string()))
        }
        (Some("web"), None) => Ok(Some(DEFAULT_PORT)),
        (Some("web"), Some(text)) => match text.parse() {
            Ok(port) => Ok(Some(port)),
            Err(_) => {
                Err(UsageError::new(format!("{text} is not a valid port")))
            }
        },
        (Some(other), _) => {
            Err(UsageError::new(format!("unknown display {other}")))
        }
    }
}

/// A live display shows the machine while it runs.
#[derive(Clone)]
pub struct LiveDisplay {
    web: WebDisplay,
    last_time: Instant,
    player: Arc<Mutex<KeyPlayer>>,
}

impl LiveDisplay {
    /// Start the display.
    ///
    /// # Arguments
    /// * `machine` - The machine to show.
    /// * `port` - TCP port of the web page, or 0 for any free one.
    ///
    /// # Returns
    /// The display.
    ///
    /// # Errors
    /// Fails if the machine has no video device or the port cannot be used.
    pub fn start(machine: &Machine, port: u16) -> Result<Self, Box<dyn Error>> {
        if machine.get_frame().is_none() {
            return Err("this machine has no video device to display".into());
        }
        let web = WebDisplay::start(port)
            .map_err(|error| format!("display port {port}: {error}"))?;
        println!("display at {}", web.get_url());
        let display = Self {
            web,
            last_time: Instant::now(),
            player: Arc::default(),
        };
        display.show_current_picture(machine);
        Ok(display)
    }

    /// Show the last complete frame, unless another one was just shown.
    ///
    /// # Arguments
    /// * `machine` - The running machine.
    pub fn show_frame(&mut self, machine: &Machine) {
        if self.last_time.elapsed() < SHORTEST_INTERVAL {
            return;
        }
        self.last_time = Instant::now();
        if let Some(frame) = machine.get_frame() {
            self.web.show_frame(frame);
        }
    }

    /// Pass on the keys pressed at the display, once per frame.
    ///
    /// # Arguments
    /// * `machine` - The running machine.
    pub fn play_keys(&self, machine: &mut Machine) {
        let mut player =
            self.player.lock().unwrap_or_else(PoisonError::into_inner);
        player.add_events(self.web.take_key_events());
        player.play_frame(machine);
    }

    /// Bring the keys of a paused machine up to date.
    ///
    /// # Arguments
    /// * `machine` - The paused machine.
    pub fn update_keys(&self, machine: &mut Machine) {
        let mut player =
            self.player.lock().unwrap_or_else(PoisonError::into_inner);
        player.add_events(self.web.take_key_events());
        player.play_all(machine);
    }

    /// Show the picture as it is now, in the middle of a frame.
    ///
    /// # Arguments
    /// * `machine` - The paused machine.
    pub fn show_current_picture(&self, machine: &Machine) {
        if let Some(frame) = machine.draw_picture() {
            self.web.show_frame(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Take the port from a command line.
    ///
    /// # Arguments
    /// * `line` - Options separated by spaces.
    ///
    /// # Returns
    /// The port.
    ///
    /// # Errors
    /// Fails like `take_display_port`.
    fn take_port(line: &str) -> Result<Option<u16>, UsageError> {
        let arguments: Vec<String> =
            line.split_whitespace().map(String::from).collect();
        take_display_port(&mut Options::parse(&arguments)?)
    }

    /// Verify valid and invalid options.
    #[test]
    fn verify_display_options() {
        assert_eq!(take_port(""), Ok(None));
        assert_eq!(take_port("--display web"), Ok(Some(DEFAULT_PORT)));
        let line = "--display web --display-port 5";
        assert_eq!(take_port(line), Ok(Some(5)));
        assert!(take_port("--display-port 5").is_err());
        assert!(take_port("--display window").is_err());
        assert!(take_port("--display web --display-port x").is_err());
    }
}
