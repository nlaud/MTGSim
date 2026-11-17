//! Binary entry point for the fake Scryfall server.

use clap::Parser;
use fake_scryfall::FakeScryfallServer;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(author, version, about = "Fake Scryfall server for testing")]
struct Args {
    /// Port to listen on (0 for dynamic port)
    #[arg(long, default_value_t = 7879)]
    port: u16,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    match FakeScryfallServer::start(args.port).await {
        Ok(server) => {
            println!(
                "Fake Scryfall server running at http://127.0.0.1:{}",
                server.addr().port()
            );
            if let Err(e) = tokio::signal::ctrl_c().await {
                eprintln!("Failed to wait for ctrl-c: {e}");
                return ExitCode::FAILURE;
            }
            println!("Shutting down fake Scryfall server...");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Failed to start fake Scryfall server: {e}");
            ExitCode::FAILURE
        }
    }
}
