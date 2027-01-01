//! The integration tests. Each file has to be named here, or in the file of the
//! directory where it is: Rust leaves out the others without a word.

mod arithmetic;
mod library;
mod messages;
mod parser {
    mod grammar;
    mod samples;
}
mod program;
mod random;
mod separation;
mod spectrum;
mod strings;
