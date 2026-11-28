//! MTGSim server binary.

use clap::Parser;
use mtg_server::ServerOptions;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "mtg-server",
    version = mtg_core::ENGINE_VERSION,
    about = "MTGSim local development and API server"
)]
struct Args {
    #[arg(long, default_value = "7878")]
    port: u16,

    #[arg(long, default_value = "apps/web/dist")]
    web_dir: PathBuf,

    #[arg(long, default_value = ".cache")]
    cache_dir: PathBuf,

    #[arg(long, default_value = "data")]
    data_dir: PathBuf,

    /// The only folder the server opens runs from.
    #[arg(long, default_value = "runs")]
    runs_dir: PathBuf,

    #[arg(long)]
    scryfall_api_base: Option<String>,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();

    let index_path = args.web_dir.join("index.html");
    if !index_path.exists() {
        eprintln!(
            "Error: web directory '{}' does not contain index.html. Run 'pnpm build' first.",
            args.web_dir.display()
        );
        std::process::exit(1);
    }

    let addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("Error: failed to bind to {}: {}", addr, err);
            std::process::exit(1);
        }
    };

    println!("MTGSim server listening on http://127.0.0.1:{}", args.port);

    let opts = ServerOptions {
        web_dir: args.web_dir,
        cache_dir: args.cache_dir,
        data_dir: args.data_dir,
        scryfall_api_base: args.scryfall_api_base,
        runs_dir: args.runs_dir,
    };

    let app = mtg_server::app_with_options(opts);
    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("Server error: {}", err);
        std::process::exit(1);
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
