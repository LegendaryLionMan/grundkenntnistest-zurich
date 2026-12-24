//! Native command line tools of the project: `gkt verify`, `gkt content`,
//! `gkt build`, `gkt cards`, `gkt align`, `gkt contrast`, `gkt audit`,
//! `gkt gate`, `gkt pdf`, `gkt docs`, `gkt deps` and `gkt release`.

#![forbid(unsafe_code)]

use std::io::Write;

use gkt_cli::cli::{self, Command};
use gkt_cli::{
    align, audit, build, cards, content, contrast, deps, docs, gate, pdf, release, verify,
};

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
                print!("{}", report.render_text());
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
        Ok(Command::Build(options)) => {
            let outcome = build::build(&options);
            print!("{}", outcome.stdout_text());
            let _ = std::io::stdout().flush();
            let error = outcome.stderr_text();
            if !error.is_empty() {
                eprint!("{error}");
            }
            outcome.exit_code()
        }
        Ok(Command::Cards(options)) => match cards::check(&options) {
            Ok(report) => {
                println!("{}", report.render());
                if report.findings > 0 && !options.report_only {
                    let _ = std::io::stdout().flush();
                    eprintln!("{}", report.message());
                }
                report.exit_code(options.report_only)
            }
            Err(message) => {
                eprintln!("gkt cards: {message}");
                1
            }
        },
        Ok(Command::Align(options)) => match align::check(&options) {
            Ok(report) => {
                println!("{}", report.render());
                if let Err(message) = report.write(&options.out) {
                    eprintln!("gkt align: {message}");
                    return 1;
                }
                if report.findings > 0 && !options.report_only {
                    let _ = std::io::stdout().flush();
                    eprintln!("{}", report.message());
                }
                report.exit_code(options.report_only)
            }
            Err(message) => {
                eprintln!("gkt align: {message}");
                1
            }
        },
        Ok(Command::Contrast(options)) => match contrast::check(&options) {
            Ok(report) => {
                print!("{}", report.render());
                if options.fix {
                    if let Err(message) = report.write(&options.out) {
                        let _ = std::io::stdout().flush();
                        eprintln!("gkt contrast: {message}");
                        return 1;
                    }
                    print!(
                        "\nRules: {} -> {}\n",
                        report.rules.len(),
                        options.out.display()
                    );
                }
                report.exit_code(options.report_only)
            }
            Err(message) => {
                eprintln!("gkt contrast: {message}");
                1
            }
        },
        Ok(Command::Audit(options)) => {
            /* The audit writes nothing to stderr, like the Python tool. */
            let findings = audit::scan(&options.root);
            print!("{}", audit::render_text(&findings, options.quiet));
            audit::exit_code(&findings)
        }
        Ok(Command::Gate(options)) => {
            let outcome = gate::run(&options);
            print!("{}", outcome.stdout_text());
            let _ = std::io::stdout().flush();
            let error = outcome.stderr_text();
            if !error.is_empty() {
                eprint!("{error}");
            }
            outcome.exit_code
        }
        Ok(Command::Pdf(options)) => match pdf::check(&options) {
            Ok(report) => {
                print!("{}", report.stdout_text());
                let _ = std::io::stdout().flush();
                report.exit_code()
            }
            Err(message) => {
                eprintln!("gkt pdf: {message}");
                1
            }
        },
        Ok(Command::Docs(options)) => {
            let outcome = docs::run(&options);
            print!("{}", outcome.stdout_text());
            let _ = std::io::stdout().flush();
            let error = outcome.stderr_text();
            if !error.is_empty() {
                eprint!("{error}");
            }
            outcome.exit_code
        }
        Ok(Command::Deps(options)) => {
            let outcome = deps::run(&options);
            print!("{}", outcome.stdout_text());
            let _ = std::io::stdout().flush();
            let error = outcome.stderr_text();
            if !error.is_empty() {
                eprint!("{error}");
            }
            outcome.exit_code
        }
        Ok(Command::Release(command)) => {
            let outcome = release::run(&command);
            print!("{}", outcome.stdout_text());
            let _ = std::io::stdout().flush();
            let error = outcome.stderr_text();
            if !error.is_empty() {
                eprint!("{error}");
            }
            outcome.exit_code
        }
        Err(message) => {
            eprintln!("gkt: {message}\n\n{}", cli::USAGE);
            2
        }
    }
}
