//! The registers of the Z80.

/// A register set holds everything the Z80 remembers between instructions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    /// Accumulator.
    pub a: u8,
    /// Flags.
    pub f: u8,
    /// High byte of BC.
    pub b: u8,
    /// Low byte of BC.
    pub c: u8,
    /// High byte of DE.
    pub d: u8,
    /// Low byte of DE.
    pub e: u8,
    /// High byte of HL.
    pub h: u8,
    /// Low byte of HL.
    pub l: u8,
    /// Alternate AF.
    pub alternate_af: u16,
    /// Alternate BC.
    pub alternate_bc: u16,
    /// Alternate DE.
    pub alternate_de: u16,
    /// Alternate HL.
    pub alternate_hl: u16,
    /// Index register IX.
    pub ix: u16,
    /// Index register IY.
    pub iy: u16,
    /// Stack pointer.
    pub sp: u16,
    /// Address of the next instruction.
    pub pc: u16,
    /// High byte of the interrupt table address.
    pub i: u8,
    /// Memory refresh counter.
    pub r: u8,
    /// Hidden address register, also called WZ. It leaks into two flag bits.
    pub memptr: u16,
    /// True if maskable interrupts are accepted.
    pub iff1: bool,
    /// Copy of `iff1` kept during a non-maskable interrupt.
    pub iff2: bool,
    /// Interrupt mode: 0, 1 or 2.
    pub interrupt_mode: u8,
}

impl Registers {
    /// Get AF as one 16-bit value.
    ///
    /// # Returns
    /// A in the high byte, F in the low byte.
    pub fn get_af(&self) -> u16 {
        u16::from_be_bytes([self.a, self.f])
    }

    /// Get BC as one 16-bit value.
    ///
    /// # Returns
    /// B in the high byte, C in the low byte.
    pub fn get_bc(&self) -> u16 {
        u16::from_be_bytes([self.b, self.c])
    }

    /// Get DE as one 16-bit value.
    ///
    /// # Returns
    /// D in the high byte, E in the low byte.
    pub fn get_de(&self) -> u16 {
        u16::from_be_bytes([self.d, self.e])
    }

    /// Get HL as one 16-bit value.
    ///
    /// # Returns
    /// H in the high byte, L in the low byte.
    pub fn get_hl(&self) -> u16 {
        u16::from_be_bytes([self.h, self.l])
    }

    /// Set A and F from one 16-bit value.
    ///
    /// # Arguments
    /// * `value` - New value of AF.
    pub fn set_af(&mut self, value: u16) {
        [self.a, self.f] = value.to_be_bytes();
    }

    /// Set B and C from one 16-bit value.
    ///
    /// # Arguments
    /// * `value` - New value of BC.
    pub fn set_bc(&mut self, value: u16) {
        [self.b, self.c] = value.to_be_bytes();
    }

    /// Set D and E from one 16-bit value.
    ///
    /// # Arguments
    /// * `value` - New value of DE.
    pub fn set_de(&mut self, value: u16) {
        [self.d, self.e] = value.to_be_bytes();
    }

    /// Set H and L from one 16-bit value.
    ///
    /// # Arguments
    /// * `value` - New value of HL.
    pub fn set_hl(&mut self, value: u16) {
        [self.h, self.l] = value.to_be_bytes();
    }
}
