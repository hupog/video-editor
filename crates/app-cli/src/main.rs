use bootstrap::Config;
use clap::Parser;
use std::process::ExitCode;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let filter = EnvFilter::try_from_env("VIDEO_EDITOR_LOG").unwrap_or_else(|_| "error".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let core = match Config::from_env()
        .map_err(Into::into)
        .and_then(|config| bootstrap::start(&config))
    {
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
