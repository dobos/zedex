//! What a device tells the machine if it makes the CPU wait.

/// A port rule tells before which T-states of a port access the device can
/// stop the CPU.
///
/// It gets all 16 bits of the port address, and whether the CPU would have to
/// wait for memory at this address. An access has 4 T-states.
pub type PortRule = fn(u16, bool) -> [bool; 4];

/// A delay table tells how long the CPU waits for memory that it shares with
/// a device.
///
/// The delays repeat with each frame. The first frame begins when the machine
/// starts. Which memory is shared, is a property of the memory.
#[derive(Clone, Debug)]
pub struct DelayTable {
    /// Delay for each T-state of a frame, at least one.
    delays: Vec<u8>,
    /// When a port access has to wait.
    port_rule: PortRule,
    /// True if the CPU also waits during its internal work.
    has_internal_delays: bool,
}

impl DelayTable {
    /// Create a table.
    ///
    /// # Arguments
    /// * `delays` - Delay for each T-state of a frame. Must not be empty.
    /// * `port_rule` - When a port access has to wait.
    /// * `has_internal_delays` - True if the CPU also waits during its internal
    ///   work, while the address of shared memory is on the bus.
    ///
    /// # Returns
    /// The table.
    pub fn new(
        delays: Vec<u8>,
        port_rule: PortRule,
        has_internal_delays: bool,
    ) -> Self {
        assert!(!delays.is_empty(), "a frame has at least one T-state");
        Self {
            delays,
            port_rule,
            has_internal_delays,
        }
    }

    /// Check whether the CPU also waits during its internal work.
    ///
    /// # Returns
    /// False if it waits only when it really uses the memory.
    pub fn has_internal_delays(&self) -> bool {
        self.has_internal_delays
    }

    /// Get the delay of an access.
    ///
    /// # Arguments
    /// * `clock` - Time at which the CPU wants to begin.
    ///
    /// # Returns
    /// T-states that it has to wait.
    pub fn get_delay(&self, clock: u64) -> u64 {
        let position = clock % self.delays.len() as u64;
        u64::from(self.delays[position as usize])
    }

    /// Find out when a port access has to wait.
    ///
    /// # Arguments
    /// * `port` - All 16 bits of the port address.
    /// * `is_like_memory` - True if memory at this address is shared.
    ///
    /// # Returns
    /// True for each of the 4 T-states before which the CPU can be stopped.
    pub fn find_port_stops(
        &self,
        port: u16,
        is_like_memory: bool,
    ) -> [bool; 4] {
        (self.port_rule)(port, is_like_memory)
    }
}
