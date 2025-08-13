use anyhow::{Result, Context};
use matrix_mind_data::{
    config::AppConfig,
    database::{
        Database,
        models::{UnderlyingAssetRepository, HistoricalDataRepository},
    },
    kite::{
        auth::KiteAuth,
        historical::HistoricalDataManager,
    },
};
use std::env;
use tracing::{info, warn, Level};
use tracing_subscriber;

#[tokio::main]
async fn main() -> Result<()> {
    // Check for help first, before any configuration loading
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        print_help();
        return Ok(());
    }

    // Initialize logging
    tracing_subscriber::fmt()
        .with_max_level(Level::INFO)
        .with_target(false)
        .init();

    info!("🚀 Starting daily historical data fetch for all underlying assets");

    // Parse command line arguments first to allow test mode
    let (days_back, batch_size, delay_ms) = parse_args(&args)?;

    // Load configuration
    let config = AppConfig::from_env()
        .context("Failed to load configuration from environment")?;

    // Connect to database
    let database = Database::from_url(&config.database.timescale_url)
        .await
        .context("Failed to connect to database")?;

    info!("✅ Connected to database");

    // Initialize repositories
    let asset_repo = UnderlyingAssetRepository::new(database.pool().clone());
    let historical_repo = HistoricalDataRepository::new(database.pool().clone());

    // Get all active underlying assets
    let assets = asset_repo.get_active().await
        .context("Failed to fetch underlying assets")?;

    info!("📊 Found {} active underlying assets", assets.len());

    if assets.is_empty() {
        warn!("No active underlying assets found. Run populate_underlying_assets first.");
        return Ok(());
    }

    // Initialize Kite authentication
    let kite_auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
    
    // Check if we have a valid access token
    let access_token = if let Some(token) = &config.kite.access_token {
        match kite_auth.validate_access_token(token).await {
            Ok(true) => token.clone(),
            Ok(false) => {
                return Err(anyhow::anyhow!(
                    "Access token invalid. Please run: cargo run --bin auto_auth"
                ));
            }
            Err(e) => {
                return Err(anyhow::anyhow!("Failed to validate access token: {}", e));
            }
        }
    } else {
        return Err(anyhow::anyhow!(
            "No access token found. Please run: cargo run --bin auto_auth"
        ));
    };

    info!("🔐 Authenticated with Kite Connect");

    // Initialize historical data manager
    let historical_manager = HistoricalDataManager::new();

    info!("📅 Fetching {} days of historical data", days_back);
    info!("⚙️ Using batch size: {}, delay: {}ms", batch_size, delay_ms);

    // Fetch daily data for all assets
    let summary = historical_manager.fetch_daily_data_for_all_assets(
        &config.kite.api_key,
        &access_token,
        &assets,
        days_back,
        &historical_repo,
        batch_size,
        delay_ms,
    ).await
    .context("Failed to fetch daily historical data")?;

    // Print final summary
    info!("🎉 Daily historical data fetch completed successfully");
    summary.log_summary();

    // Optional: Get and display database statistics
    if let Ok(stats) = historical_repo.get_stats().await {
        info!("📈 Database Statistics:");
        info!("   Total Records: {}", stats.0);
        info!("   Unique Instruments: {}", stats.1);
        info!("   Records by Interval:");
        for (interval, count) in stats.2 {
            info!("     {}: {}", interval, count);
        }
    }

    Ok(())
}

/// Parse command line arguments
fn parse_args(args: &[String]) -> Result<(u32, usize, u64)> {
    let mut days_back = 30; // Default: last 30 days
    let mut batch_size = 10; // Default: 10 instruments per batch
    let mut delay_ms = 200; // Default: 200ms delay between requests

    // Simple argument parsing
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--days" | "-d" => {
                if i + 1 < args.len() {
                    days_back = args[i + 1].parse()
                        .context("Invalid days argument")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--days requires a value"));
                }
            }
            "--batch-size" | "-b" => {
                if i + 1 < args.len() {
                    batch_size = args[i + 1].parse()
                        .context("Invalid batch-size argument")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--batch-size requires a value"));
                }
            }
            "--delay" => {
                if i + 1 < args.len() {
                    delay_ms = args[i + 1].parse()
                        .context("Invalid delay argument")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--delay requires a value"));
                }
            }
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            "--quick" => {
                // Quick mode: last 7 days, smaller batches, faster
                days_back = 7;
                batch_size = 5;
                delay_ms = 100;
                i += 1;
            }
            "--comprehensive" => {
                // Comprehensive mode: last 365 days, larger batches, slower
                days_back = 365;
                batch_size = 20;
                delay_ms = 500;
                i += 1;
            }
            "--test" => {
                // Test mode: last 2 days, small batch, minimal delay
                days_back = 2;
                batch_size = 3;
                delay_ms = 50;
                i += 1;
            }
            _ => {
                warn!("Unknown argument: {}", args[i]);
                i += 1;
            }
        }
    }

    // Validate arguments
    if days_back == 0 {
        return Err(anyhow::anyhow!("Days back must be greater than 0"));
    }
    if batch_size == 0 {
        return Err(anyhow::anyhow!("Batch size must be greater than 0"));
    }

    Ok((days_back, batch_size, delay_ms))
}

/// Print help message
fn print_help() {
    println!("Daily Historical Data Fetcher");
    println!("=============================");
    println!();
    println!("Fetches daily OHLCV data for all underlying assets from Kite Connect API");
    println!();
    println!("USAGE:");
    println!("    fetch_daily_data [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("    -d, --days <DAYS>           Number of days to fetch (default: 30)");
    println!("    -b, --batch-size <SIZE>     Number of instruments per batch (default: 10)");
    println!("    --delay <MS>                Delay between requests in milliseconds (default: 200)");
    println!("    --quick                     Quick mode: 7 days, small batches");
    println!("    --comprehensive             Comprehensive mode: 365 days, large batches");
    println!("    --test                      Test mode: 2 days, minimal delay");
    println!("    -h, --help                  Print this help message");
    println!();
    println!("EXAMPLES:");
    println!("    fetch_daily_data                    # Fetch last 30 days");
    println!("    fetch_daily_data --days 90          # Fetch last 90 days");
    println!("    fetch_daily_data --quick             # Quick mode");
    println!("    fetch_daily_data --comprehensive     # Full year of data");
    println!("    fetch_daily_data --test              # Test with minimal data");
    println!();
    println!("ENVIRONMENT VARIABLES:");
    println!("    KITE_API_KEY                Kite Connect API key");
    println!("    KITE_API_SECRET             Kite Connect API secret");
    println!("    KITE_ACCESS_TOKEN           Kite Connect access token (optional)");
    println!("    DATABASE_URL                PostgreSQL database connection string");
    println!();
    println!("NOTES:");
    println!("    - The program will automatically skip instruments that already have recent data");
    println!("    - Rate limiting is applied to respect Kite Connect API limits");
    println!("    - Data is stored in the historical_data table");
    println!("    - Run with RUST_LOG=debug for detailed logging");
}
