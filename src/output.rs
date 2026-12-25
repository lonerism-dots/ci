use std::fmt::Display;
use std::io::{self, IsTerminal};

pub fn error(message: impl Display) {
    if io::stderr().is_terminal() {
        eprintln!("\x1b[31merror:\x1b[0m {message}");
    } else {
        eprintln!("error: {message}");
    }
}
