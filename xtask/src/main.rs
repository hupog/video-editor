mod arch;

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() != Some("arch") {
        eprintln!("usage: cargo xtask arch");
        return ExitCode::FAILURE;
    }
    match arch::check_workspace() {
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
