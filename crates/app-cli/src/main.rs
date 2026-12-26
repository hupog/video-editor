use bootstrap::{LogSource, Setup};
use clap::Parser;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let started = Setup::load()
        .map_err(|error| error.to_string())
        .and_then(|setup| {
            let config = setup.config();
            bootstrap::record(&config.data_dir, LogSource::Commands);
            bootstrap::start(&config).map_err(|error| error.to_string())
        });
    let core = match started {
        Ok(core) => core,
        Err(error) => {
            eprintln!("No se pudo arrancar: {error}");
            return ExitCode::FAILURE;
        }
    };
    match cli::run(&core, cli.command, &mut std::io::stdout()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
