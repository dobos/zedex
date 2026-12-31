//! The integration tests. Each file has to be named here, or in the file of the
//! directory where it is: Rust leaves out the others without a word.

mod debug;
mod device;
mod host {
    mod display;
}
mod target {
    mod cpu {
        mod z80 {
            mod disassembler;
            mod exercisers;
            mod instructions;
        }
    }
    mod platform {
        mod spectrum {
            mod device {
                mod tape;
            }
            mod rom {
                mod original {
                    mod basic;
                }
            }
            mod spectrum48;
        }
    }
}
