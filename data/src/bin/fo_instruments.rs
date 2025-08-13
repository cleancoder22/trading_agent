use anyhow::Result;
use clap::Command;
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use matrix_mind_data::kite::instruments::InstrumentManager;
use tracing::{error, info};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let matches = Command::new("F&O Instruments Fetcher")
        .version("1.0")
        .about("Fetch and display F&O stocks and instruments from Kite Connect")
        .subcommand(
            Command::new("list")
                .about("List all F&O underlying stocks")
        )
        .subcommand(
            Command::new("detailed")
                .about("Show detailed F&O instruments breakdown")
        )
        .subcommand(
            Command::new("futures")
                .about("Show only futures instruments")
        )
        .subcommand(
            Command::new("stats")
                .about("Show F&O market statistics")
        )
        .get_matches();

    match matches.subcommand() {
        Some(("list", _)) => handle_list_stocks().await,
        Some(("detailed", _)) => handle_detailed_view().await,
        Some(("futures", _)) => handle_futures_only().await,
        Some(("stats", _)) => handle_market_stats().await,
        _ => {
            println!("📊 Matrix Mind F&O Instruments");
            println!("==============================");
            println!();
            println!("Available commands:");
            println!("  list     - List all F&O underlying stocks");
            println!("  detailed - Show detailed breakdown");
            println!("  futures  - Show only futures");
            println!("  stats    - Show market statistics");
            println!();
            println!("Usage: cargo run --bin fo_instruments [COMMAND]");
            Ok(())
        }
    }
}

async fn handle_list_stocks() -> Result<()> {
    info!("📊 Fetching F&O stocks list...");
    
    let config = load_config()?;
    
    // Check authentication
    let access_token = match config.kite.access_token {
        Some(token) => {
            let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
            match auth.validate_access_token(&token).await {
                Ok(true) => token,
                Ok(false) => {
                    error!("❌ Access token is invalid. Please run: cargo run --bin auto_auth run");
                    return Err(anyhow::anyhow!("Invalid access token"));
                }
                Err(e) => {
                    error!("❌ Error validating token: {}", e);
                    return Err(e);
                }
            }
        }
        None => {
            error!("❌ No access token found. Please run: cargo run --bin auto_auth run");
            return Err(anyhow::anyhow!("No access token"));
        }
    };

    // Fetch instruments
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    
    // Filter F&O instruments
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    let fo_stocks = instrument_manager.get_fo_underlying_stocks(&fo_instruments);

    // Display results
    println!("🎯 Futures Stocks ({} stocks)", fo_stocks.len());
    println!("===============================================");
    println!();

    for (index, stock) in fo_stocks.iter().enumerate() {
        println!("{}. {} ({})", 
            index + 1, 
            stock.underlying_symbol, 
            stock.name
        );
        
        if index < 20 { // Show details for first 20
            println!("   📦 Lot Size: {}", stock.lot_size);
            println!("   📈 Futures Contracts: {}", stock.futures_count);
            println!("   📅 Expiries: {}", stock.available_expiries.join(", "));
            println!();
        }
    }

    if fo_stocks.len() > 20 {
        println!("... and {} more stocks", fo_stocks.len() - 20);
        println!();
        println!("💡 Use 'cargo run --bin fo_instruments detailed' for full list");
    }

    println!("📊 Summary:");
    println!("   Total Futures Stocks: {}", fo_stocks.len());
    println!("   Total Futures Contracts: {}", fo_instruments.len());

    Ok(())
}

async fn handle_detailed_view() -> Result<()> {
    info!("📊 Fetching detailed F&O instruments...");
    
    let config = load_config()?;
    let access_token = get_valid_token(&config).await?;
    
    // Fetch instruments
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    let fo_stocks = instrument_manager.get_fo_underlying_stocks(&fo_instruments);

    println!("📊 Detailed F&O Instruments View");
    println!("=================================");
    println!();

    for stock in &fo_stocks {
        println!("🏢 {} ({})", stock.underlying_symbol, stock.name);
        println!("   📦 Lot Size: {} | 💱 Tick Size: {}", stock.lot_size, stock.tick_size);
        println!("   📈 Futures Contracts: {}", stock.futures_count);
        println!("   📅 Available Expiries:");
        for expiry in &stock.available_expiries {
            println!("      • {}", expiry);
        }
        println!();
    }

    Ok(())
}

async fn handle_futures_only() -> Result<()> {
    info!("📈 Fetching futures instruments...");
    
    let config = load_config()?;
    let access_token = get_valid_token(&config).await?;
    
    // Fetch instruments
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    
    // Filter only futures
    let futures: Vec<_> = fo_instruments
        .iter()
        .filter(|inst| inst.instrument_type == "FUT")
        .collect();

    println!("📈 NSE Futures Contracts ({} contracts)", futures.len());
    println!("==========================================");
    println!();

    let mut current_underlying = String::new();
    for future in &futures {
        let underlying = instrument_manager.extract_underlying_symbol(&future.tradingsymbol, &future.instrument_type);
        
        if underlying != current_underlying {
            if !current_underlying.is_empty() {
                println!();
            }
            println!("🏢 {}", underlying);
            current_underlying = underlying.clone();
        }
        
        println!("   📈 {} | Expiry: {} | Lot: {} | Token: {}", 
            future.tradingsymbol,
            future.expiry.as_ref().unwrap_or(&"N/A".to_string()),
            future.lot_size,
            future.instrument_token
        );
    }

    println!();
    println!("📊 Total Futures Contracts: {}", futures.len());

    Ok(())
}

async fn handle_market_stats() -> Result<()> {
    info!("📊 Generating F&O market statistics...");
    
    let config = load_config()?;
    let access_token = get_valid_token(&config).await?;
    
    // Fetch instruments
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    let fo_stocks = instrument_manager.get_fo_underlying_stocks(&fo_instruments);

    // Calculate statistics
    let avg_lot_size = fo_stocks.iter().map(|s| s.lot_size as f64).sum::<f64>() / fo_stocks.len() as f64;
    
    // Group by lot sizes
    let mut lot_size_groups: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for stock in &fo_stocks {
        *lot_size_groups.entry(stock.lot_size).or_insert(0) += 1;
    }

    println!("📊 Futures Market Statistics");
    println!("========================");
    println!();
    println!("📈 Instrument Counts:");
    println!("   Total Futures Contracts: {}", fo_instruments.len());
    println!();
    println!("🏢 Underlying Stocks:");
    println!("   Total Futures Stocks: {}", fo_stocks.len());
    println!("   Average Lot Size: {:.0}", avg_lot_size);
    println!();
    println!("📦 Lot Size Distribution:");
    let mut lot_sizes: Vec<_> = lot_size_groups.iter().collect();
    lot_sizes.sort_by_key(|&(lot_size, _)| lot_size);
    
    for (lot_size, count) in lot_sizes {
        println!("   Lot Size {}: {} stocks", lot_size, count);
    }
    
    println!();
    println!("🎯 Top 10 Most Traded Stocks (by futures contracts):");
    let mut stock_instrument_counts: Vec<_> = fo_stocks.iter()
        .map(|stock| (stock, stock.futures_count))
        .collect();
    stock_instrument_counts.sort_by(|a, b| b.1.cmp(&a.1));
    
    for (index, (stock, total_instruments)) in stock_instrument_counts.iter().take(10).enumerate() {
        println!("   {}. {} - {} instruments", 
            index + 1, 
            stock.underlying_symbol, 
            total_instruments
        );
    }

    Ok(())
}

async fn get_valid_token(config: &matrix_mind_data::config::AppConfig) -> Result<String> {
    match &config.kite.access_token {
        Some(token) => {
            info!("Found access token: {}...", &token[..8]);
            let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
            match auth.validate_access_token(token).await {
                Ok(true) => {
                    info!("✅ Token validation successful");
                    Ok(token.clone())
                }
                Ok(false) => {
                    error!("❌ Access token is invalid. Please run: cargo run --bin auto_auth run");
                    Err(anyhow::anyhow!("Invalid access token"))
                }
                Err(e) => {
                    error!("❌ Error validating token: {}", e);
                    Err(e)
                }
            }
        }
        None => {
            error!("❌ No access token found. Please run: cargo run --bin auto_auth run");
            Err(anyhow::anyhow!("No access token"))
        }
    }
}
