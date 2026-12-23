//! Native command line tools of the project: `gkt verify` and `gkt content`.

#![forbid(unsafe_code)]

use std::io::Write;

use gkt_cli::cli::{self, Command};
use gkt_cli::{content, verify};

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    match cli::parse_args(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            0
        }
        Ok(Command::Verify(options)) => match verify::verify(&options) {
            Ok(report) => {
                print!("{}", report.render());
                report.exit_code()
            }
            Err(message) => {
                eprintln!("gkt verify: {message}");
                1
            }
        },
        Ok(Command::Content(options)) => match content::check(&options.root) {
            Ok(report) => {
                print!("{}", report.render());
                if report.problems.is_empty() {
                    println!("ok");
                } else {
                    let _ = std::io::stdout().flush();
                    eprintln!("Problems:\n - {}", report.problems.join("\n - "));
                }
                report.exit_code()
            }
            Err(message) => {
                eprintln!("gkt content: {message}");
                1
            }
        },
        Err(message) => {
            eprintln!("gkt: {message}\n\n{}", cli::USAGE);
            2
        }
    }
}
