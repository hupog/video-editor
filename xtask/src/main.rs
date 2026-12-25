mod arch;
mod paths;

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() != Some("arch") {
        eprintln!("usage: cargo xtask arch");
        return ExitCode::FAILURE;
    }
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
