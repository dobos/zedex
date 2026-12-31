//! The integration tests. Each file has to be named here, or in the file of the
//! directory where it is: Rust leaves out the others without a word.

mod comfort;
mod messages;
mod programs;
mod structure;
mod target {
    mod spectrum {
        mod rom_names;
    }
    mod z80 {
        mod effects;
        mod instructions;
    }
}
