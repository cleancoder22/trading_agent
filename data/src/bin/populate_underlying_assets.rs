use anyhow::Result;
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use matrix_mind_data::kite::instruments::{InstrumentManager, Instrument};
use matrix_mind_data::database::{Database, models::{UnderlyingAssetRepository, CreateUnderlyingAsset}};
use rust_decimal::Decimal;
use tracing::error;

/// Helper function to determine asset type based on symbol
fn determine_asset_type(underlying_symbol: &str, all_instruments: &[Instrument]) -> String {
    // Check if an EQ instrument exists for this symbol
    if all_instruments.iter().any(|inst| 
        inst.tradingsymbol == underlying_symbol && inst.instrument_type == "EQ") {
        "EQUITY".to_string()
    } else {
        "INDEX".to_string()  // No EQ instrument = it's an index
    }
}

/// Find equity instrument token for historical data (not futures!)
fn find_equity_instrument<'a>(underlying: &str, instruments: &'a [Instrument]) -> Option<&'a Instrument> {
    // First, try to find exact EQ match on NSE
    instruments
        .iter()
        .find(|inst| {
            inst.instrument_type == "EQ" && 
            inst.tradingsymbol == underlying &&
            inst.exchange == "NSE"  // Prefer NSE for equity
        })
        .or_else(|| {
            // Fallback: find any EQ instrument with this symbol
            instruments
                .iter()
                .find(|inst| {
                    inst.instrument_type == "EQ" && 
                    inst.tradingsymbol == underlying
                })
        })
}

/// Find current month futures contract for lot size and tick size info
fn find_current_futures_contract<'a>(underlying: &str, instruments: &'a [&'a Instrument]) -> Option<&'a Instrument> {
    // Find all futures for this underlying
    let mut futures: Vec<&Instrument> = instruments
        .iter()
        .filter(|inst| {
            inst.instrument_type == "FUT" && 
            inst.tradingsymbol.starts_with(underlying) &&
            inst.expiry.is_some()
        })
        .copied()
        .collect();
    
    // Sort by expiry date to get current month
    futures.sort_by(|a, b| {
        let default_expiry = String::new();
        let expiry_a = a.expiry.as_ref().unwrap_or(&default_expiry);
        let expiry_b = b.expiry.as_ref().unwrap_or(&default_expiry);
        expiry_a.cmp(expiry_b)
    });
    
    // Return the first one (current month)
    futures.first().copied()
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    println!("🚀 Populating underlying_assets_futures with EQUITY tokens...\n");

    // Load configuration
    let config = load_config()?;
    
    // Validate access token
    let access_token = match config.kite.access_token {
        Some(token) => {
            let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
            match auth.validate_access_token(&token).await {
                Ok(true) => token,
                _ => {
                    println!("❌ Access token invalid. Please run: cargo run --bin auto_auth run");
                    return Ok(());
                }
            }
        }
        None => {
            println!("❌ No access token found. Please run: cargo run --bin auto_auth run");
            return Ok(());
        }
    };

    // Connect to database
    println!("🔌 Connecting to database...");
    let database = Database::from_env().await?;
    
    // Test connection
    database.test_connection().await?;
    
    // Get repository
    let repo = UnderlyingAssetRepository::new(database.pool().clone());

    // Fetch instruments from Kite Connect
    println!("📥 Fetching instruments from Kite Connect...");
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    
    println!("✅ Fetched {} total instruments", instruments.len());

    // Filter to F&O instruments to get the underlying stocks
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    println!("🎯 Found {} futures instruments", fo_instruments.len());

    // Get underlying stocks from F&O instruments
    let fo_stocks = instrument_manager.get_fo_underlying_stocks(&fo_instruments);
    println!("📊 Found {} unique underlying assets", fo_stocks.len());

    // Start population - process all underlying assets
    println!("\n🔄 Starting database population with EQUITY tokens...");
    let mut success_count = 0;
    let mut error_count = 0;
    let mut equity_found = 0;
    let mut index_found = 0;

    // Process each unique underlying asset
    for stock in &fo_stocks {
        // Find EQUITY instrument for historical data (not futures!)
        let equity_instrument = find_equity_instrument(&stock.underlying_symbol, &instruments);
        
        // Find current futures for lot size and trading info
        let current_futures = find_current_futures_contract(&stock.underlying_symbol, &fo_instruments);

        let (instrument_token, exchange_token, exchange, lot_size, tick_size) = 
            if let Some(equity) = equity_instrument {
                equity_found += 1;
                println!("📈 EQUITY found for {}: token {} (historical data available)", 
                    stock.underlying_symbol, equity.instrument_token);
                
                // Use equity token for historical data, futures info for trading parameters
                let (lot, tick) = if let Some(futures) = current_futures {
                    (futures.lot_size, futures.tick_size)
                } else {
                    (stock.lot_size, stock.tick_size)
                };
                
                (
                    equity.instrument_token as i64,     // EQUITY token for historical data
                    equity.exchange_token as i64,       // EQUITY exchange token
                    equity.exchange.clone(),             // Usually NSE for equity
                    lot as i32,                         // Lot size from futures
                    tick                                // Tick size from futures
                )
            } else if let Some(futures) = current_futures {
                index_found += 1;
                println!("📊 INDEX detected for {}: token {} (limited historical data)", 
                    stock.underlying_symbol, futures.instrument_token);
                
                // For indices, use futures token (no equity equivalent)
                (
                    futures.instrument_token as i64,
                    futures.exchange_token as i64,
                    futures.exchange.clone(),
                    futures.lot_size as i32,
                    futures.tick_size
                )
            } else {
                error!("❌ No instrument found for {}", stock.underlying_symbol);
                error_count += 1;
                continue;
            };

        let asset_type = determine_asset_type(&stock.underlying_symbol, &instruments);

        let asset = CreateUnderlyingAsset {
            symbol: stock.underlying_symbol.clone(),
            name: stock.name.clone(),
            asset_type: asset_type.clone(),
            instrument_token,
            exchange_token,
            exchange,
            lot_size,
            tick_size: Decimal::try_from(tick_size)?,
            is_active: true,
            // For now, we'll set the current month token to the found instrument token
            // These can be updated later with a dedicated futures contract sync
            current_month_token: Some(instrument_token),
            next_month_token: None,
            far_month_token: None,
        };

        match repo.upsert(asset).await {
            Ok(created_asset) => {
                let token_type = if asset_type == "EQUITY" { "EQ" } else { "FUT" };
                println!("✅ {} ({}): {} - Type: {} | Token: {} [{}] | Lot: {}", 
                    created_asset.symbol, 
                    created_asset.exchange,
                    created_asset.name, 
                    created_asset.asset_type,
                    created_asset.instrument_token,
                    token_type,
                    created_asset.lot_size
                );
                success_count += 1;
            }
            Err(e) => {
                error!("❌ Failed to insert {}: {}", stock.underlying_symbol, e);
                error_count += 1;
            }
        }
    }

    // Summary
    println!("\n📊 Population Summary:");
    println!("   ✅ Successfully processed: {}", success_count);
    println!("   📈 Equity tokens (full historical): {}", equity_found);
    println!("   📊 Index tokens (limited historical): {}", index_found);
    println!("   ❌ Errors: {}", error_count);
    println!("   📈 Total underlying assets in database: {}", repo.count_active().await?);

    // Show some statistics
    println!("\n📋 Database Statistics:");
    let equity_count = repo.get_by_asset_type("EQUITY").await?.len();
    let index_count = repo.get_by_asset_type("INDEX").await?.len();
    
    println!("   📈 EQUITY assets: {} (will have years of historical data)", equity_count);
    println!("   📊 INDEX assets: {} (will have limited historical data)", index_count);

    // Show top 10 assets by name
    let all_assets = repo.get_active().await?;
    println!("\n🔝 Top 10 Assets (alphabetical):");
    for (i, asset) in all_assets.iter().take(10).enumerate() {
        let token_type = if asset.asset_type == "EQUITY" { "EQ" } else { "IDX" };
        println!("   {}. {} ({}) - Token: {} [{}] | Lot: {} | Tick: {}", 
            i + 1, 
            asset.symbol, 
            asset.exchange,
            asset.instrument_token,
            token_type,
            asset.lot_size, 
            asset.tick_size
        );
    }

    if all_assets.len() > 10 {
        println!("   ... and {} more assets", all_assets.len() - 10);
    }

    database.close().await;
    println!("\n🎉 Population completed with EQUITY tokens for historical data!");
    println!("💡 Now the bulk historical fetcher should get years of data for equity instruments!");

    Ok(())
}
