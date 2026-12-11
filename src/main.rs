mod catalog;
mod config;
mod export;
mod filters;
mod logging;
mod platform;
mod previews;
mod ui;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing::info;

use crate::catalog::schema::{SchemaProfile, inspect_catalog};
use crate::catalog::{OpenMode, load_catalog_with_progress};

#[derive(Parser)]
#[command(
    name = "lightroom_light",
    version,
    about = "Read-only Lightroom Classic catalog browser and quick exporter (macOS Catalina + Apple Silicon)"
)]
struct Cli {
    /// Optional external TOML schema profile override for newer Lightroom Classic versions
    #[arg(long, global = true)]
    schema: Option<PathBuf>,

    /// Enable verbose debug logging (writes to stderr and ~/Library/Logs/LightroomLight/lightroom_light.log)
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Option<Command>,

    /// Optional .lrcat catalog path to open directly in the GUI
    catalog: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Inspect a .lrcat file read-only and verify schema compatibility
    Inspect {
        /// Path to the .lrcat SQLite database
        catalog: PathBuf,
        /// Also print column names for every inspected table
        #[arg(long)]
        columns: bool,
        /// Run a full end-to-end read-only catalog load to verify every row & column type
        #[arg(long)]
        load: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let log_path = logging::init_logging(cli.verbose);
    info!(
        version = env!("CARGO_PKG_VERSION"),
        log_file = %log_path.display(),
        "Starting lightroom_light"
    );

    let profile = match &cli.schema {
        Some(path) => SchemaProfile::from_file(path)?,
        None => SchemaProfile::default_bundled()?,
    };

    match cli.command {
        Some(Command::Inspect {
            catalog,
            columns,
            load,
        }) => {
            let report = inspect_catalog(&catalog, &profile)?;
            println!("Catalog:         {}", catalog.display());
            println!("Schema profile:  {} ({})", profile.name, profile.description);
            println!("Adobe_DBVersion: {}", report.db_version);
            println!("SQLite version:  {}", report.sqlite_version);
            println!("Total tables:    {}", report.total_tables);
            println!("Log file:        {}", log_path.display());
            println!();

            if report.missing_required_tables.is_empty() {
                println!("Required tables: OK");
            } else {
                println!(
                    "Missing REQUIRED tables: {}",
                    report.missing_required_tables.join(", ")
                );
            }

            if !report.missing_optional_tables.is_empty() {
                println!(
                    "Missing optional tables: {}",
                    report.missing_optional_tables.join(", ")
                );
            }

            println!("\nQuery checks:");
            for (name, res) in &report.query_checks {
                match res {
                    Ok(count) => println!("  [OK]   {name:<20} -> {count} rows"),
                    Err(err) => println!("  [FAIL] {name:<20} -> {err}"),
                }
            }

            if columns {
                println!("\nInspected table columns:");
                for (table, cols) in &report.table_columns {
                    println!("  {table}: {}", cols.join(", "));
                }
            }

            if load {
                println!("\nRunning full read-only catalog load test...");
                let data = load_catalog_with_progress(&catalog, &profile, OpenMode::Auto, |_| {})?;
                println!(
                    "Full load OK: {} photos, {} folders, {} collections, {} date years, {} unique interned strings",
                    data.stats.photo_count,
                    data.stats.folder_count,
                    data.stats.collection_count,
                    data.date_tree.len(),
                    data.interner.len()
                );
            }

            Ok(())
        }
        None => ui::run_gui(cli.catalog, profile),
    }
}
