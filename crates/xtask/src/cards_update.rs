//! Command line automation for downloading and updating Scryfall card data.

use mtg_cards::{BulkImporter, CardDatabase, DownloadProgress, ScryfallClient, UpdatePhase};
use std::io::Write;
use std::path::Path;

pub fn run_cards_update(repo_root: &Path, api_base: Option<&str>) -> anyhow::Result<()> {
    let cache_dir = repo_root.join(".cache");
    let db_path = cache_dir.join("cards.sqlite");

    println!("Card cache directory: {}", cache_dir.display());
    println!("Database path: {}", db_path.display());
    if let Some(base) = api_base {
        println!("API base URL: {base}");
    } else {
        println!("API base URL: https://api.scryfall.com");
    }

    let client = ScryfallClient::new(api_base);
    let db = CardDatabase::open(&db_path)?;
    let importer = BulkImporter::new(&client, &db, &cache_dir);

    println!("Checking for card data updates...");
    let on_progress = |p: DownloadProgress| {
        if p.phase == UpdatePhase::Importing {
            println!();
            println!("Importing the card database...");
            return;
        }
        if let Some(total) = p.bytes_total {
            let pct = (p.bytes_done as f64 / total as f64) * 100.0;
            let mb_done = p.bytes_done as f64 / (1024.0 * 1024.0);
            let mb_total = total as f64 / (1024.0 * 1024.0);
            print!(
                "\rDownloading file {} of {}: {:.1} / {:.1} MB ({:.1}%)",
                p.file_index, p.file_count, mb_done, mb_total, pct
            );
        } else {
            let mb_done = p.bytes_done as f64 / (1024.0 * 1024.0);
            print!(
                "\rDownloading file {} of {}: {:.1} MB",
                p.file_index, p.file_count, mb_done
            );
        }
        std::io::stdout().flush().ok();
    };

    let summary = importer
        .update(on_progress)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    println!();
    println!("Update complete!");
    println!(
        "Summary: {} cards, {} printings, {} rulings, {} files downloaded in {:.2}s",
        summary.cards,
        summary.printings,
        summary.rulings,
        summary.files_downloaded,
        summary.elapsed_millis as f64 / 1000.0
    );

    Ok(())
}
