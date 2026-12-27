mod arch;
mod licenses;
mod paths;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some("arch") => check(),
        Some("licenses") => {
            match licenses::collect(&arguments.next().unwrap_or_else(|| licenses::WINDOWS.into())) {
                Ok(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: cargo xtask <arch|licenses [platform]>");
            ExitCode::FAILURE
        }
    }
}

fn check() -> ExitCode {
    let checked = arch::check_workspace().and_then(|mut violations| {
        violations.extend(paths::check_files()?);
        Ok(violations)
    });
    match checked {
        Ok(violations) if violations.is_empty() => {
            println!("architecture ok");
            ExitCode::SUCCESS
        }
        Ok(violations) => {
            for violation in violations {
                eprintln!("{violation}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
