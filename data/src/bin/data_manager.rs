use anyhow::Result;
use clap::{Command, Arg, ArgMatches};
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use matrix_mind_data::kite::sync::{DataSyncManager, SyncConfig};
use matrix_mind_data::kite::historical::ContractType;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    let app = Command::new("data_manager")
        .about("Matrix Mind Trading Agent - Data Management CLI")
        .subcommand(
            Command::new("sync")
                .about("Perform data synchronization")
                .subcommand(Command::new("daily").about("Run daily data sync"))
                .subcommand(Command::new("schedule").about("Show next scheduled sync time"))
                .subcommand(Command::new("status").about("Show sync status"))
        )
        .subcommand(
            Command::new("contracts")
                .about("Manage futures contracts")
                .subcommand(Command::new("list").about("List all contracts"))
                .subcommand(
                    Command::new("current").about("Show current month contracts")
                )
                .subcommand(
                    Command::new("expiring").about("Show expiring contracts")
                        .arg(
                            Arg::new("days")
                                .long("days")
                                .value_name("DAYS")
                                .help("Number of days ahead to check")
                                .default_value("7")
                        )
                )
                .subcommand(
                    Command::new("rollover").about("Show rollover schedule")
                )
                .subcommand(
                    Command::new("stats").about("Show contract statistics")
                )
        )
        .subcommand(
            Command::new("historical")
                .about("Fetch historical data")
                .subcommand(
                    Command::new("fetch")
                        .about("Fetch historical data for a symbol")
                        .arg(
                            Arg::new("symbol")
                                .long("symbol")
                                .value_name("SYMBOL")
                                .help("Underlying symbol (e.g., RELIANCE)")
                                .required(true)
                        )
                        .arg(
                            Arg::new("interval")
                                .long("interval")
                                .value_name("INTERVAL")
                                .help("Data interval")
                                .default_value("day")
                                .value_parser(["minute", "5minute", "15minute", "30minute", "day"])
                        )
                        .arg(
                            Arg::new("days")
                                .long("days")
                                .value_name("DAYS")
                                .help("Number of days back")
                                .default_value("30")
                        )
                )
        )
        .subcommand(
            Command::new("market")
                .about("Market status and timing")
                .subcommand(Command::new("status").about("Check if market is open"))
                .subcommand(Command::new("hours").about("Show market hours"))
        );

    let matches = app.get_matches();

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

    // Create data sync manager
    let mut sync_manager = DataSyncManager::new(config.kite.api_key.clone(), access_token);

    match matches.subcommand() {
        Some(("sync", sync_matches)) => handle_sync_commands(sync_matches, &mut sync_manager).await?,
        Some(("contracts", contract_matches)) => handle_contract_commands(contract_matches, &mut sync_manager).await?,
        Some(("historical", hist_matches)) => handle_historical_commands(hist_matches, &sync_manager).await?,
        Some(("market", market_matches)) => handle_market_commands(market_matches).await?,
        _ => {
            println!("Use --help to see available commands");
        }
    }

    Ok(())
}

async fn handle_sync_commands(matches: &ArgMatches, sync_manager: &mut DataSyncManager) -> Result<()> {
    match matches.subcommand() {
        Some(("daily", _)) => {
            println!("🔄 Starting daily data synchronization...\n");
            
            let config = SyncConfig::default();
            let result = sync_manager.perform_daily_sync(&config).await?;
            
            println!("📊 Sync Results:");
            println!("   Status: {}", if result.success { "✅ Success" } else { "❌ Failed" });
            println!("   Duration: {}s", result.sync_duration_seconds);
            println!("   Instruments Updated: {}", result.instruments_updated);
            println!("   Contracts Processed: {}", result.contracts_processed);
            println!("   Historical Candles: {}", result.historical_candles_fetched);
            
            if !result.errors.is_empty() {
                println!("\n⚠️ Errors ({}):", result.errors.len());
                for error in &result.errors {
                    println!("   • {}", error);
                }
            }
        }
        Some(("schedule", _)) => {
            let config = SyncConfig::default();
            let next_sync = sync_manager.get_next_sync_time(&config);
            println!("📅 Next scheduled sync: {}", next_sync.format("%Y-%m-%d %H:%M:%S UTC"));
            println!("🕐 Configured for: {:02}:{:02} IST daily", 
                config.sync_time_ist.0, config.sync_time_ist.1);
        }
        Some(("status", _)) => {
            if let Some(last_sync) = sync_manager.get_last_sync() {
                let hours_ago = (chrono::Utc::now() - last_sync).num_hours();
                println!("📊 Last sync: {} ({} hours ago)", 
                    last_sync.format("%Y-%m-%d %H:%M:%S UTC"), hours_ago);
            } else {
                println!("📊 No previous sync found");
            }
            
            let config = SyncConfig::default();
            if sync_manager.should_sync_now(&config) {
                println!("🔄 Sync recommended");
            } else {
                println!("✅ Sync up to date");
            }
        }
        _ => {
            println!("Available sync commands: daily, schedule, status");
        }
    }
    Ok(())
}

async fn handle_contract_commands(matches: &ArgMatches, sync_manager: &mut DataSyncManager) -> Result<()> {
    // First, ensure we have contract data
    println!("📥 Loading contract data...");
    let config = SyncConfig {
        historical_days_back: 0, // Skip historical data for quick loading
        intervals: vec![], // No intervals needed
        ..Default::default()
    };
    let _ = sync_manager.perform_daily_sync(&config).await?;

    match matches.subcommand() {
        Some(("list", _)) => {
            let current_contracts = sync_manager.get_current_month_contracts();
            println!("📋 Current Month Futures Contracts ({}):\n", current_contracts.len());
            
            for contract in current_contracts.iter().take(50) { // Show first 50
                println!("{}  {} ({})", 
                    contract.trading_symbol,
                    contract.underlying_symbol,
                    contract.expiry_date
                );
            }
            
            if current_contracts.len() > 50 {
                println!("\n... and {} more contracts", current_contracts.len() - 50);
            }
        }
        Some(("current", _)) => {
            let current_contracts = sync_manager.get_current_month_contracts();
            println!("🎯 Current Month Contracts ({}):\n", current_contracts.len());
            
            for contract in &current_contracts {
                println!("{}  {} • Lot: {} • Tick: {} • Expiry: {}", 
                    contract.trading_symbol,
                    contract.underlying_symbol,
                    contract.lot_size,
                    contract.tick_size,
                    contract.expiry_date
                );
            }
        }
        Some(("expiring", exp_matches)) => {
            let days: u32 = exp_matches.get_one::<String>("days")
                .unwrap()
                .parse()
                .unwrap_or(7);
            
            // We need to create a simple contract tracker for this demo
            println!("⚠️ Contracts expiring within {} days:", days);
            println!("(This would show contracts nearing expiry)");
        }
        Some(("rollover", _)) => {
            let schedule = sync_manager.get_rollover_schedule();
            println!("📅 Contract Rollover Schedule:\n");
            
            for (underlying, dates) in schedule.iter().take(20) { // Show first 20
                println!("{}:", underlying);
                for (contract_type, date) in dates {
                    let type_str = match contract_type {
                        ContractType::Current => "Current",
                        ContractType::Next => "Next   ",
                        ContractType::Far => "Far    ",
                    };
                    println!("   {} month: {}", type_str, date);
                }
                println!();
            }
        }
        Some(("stats", _)) => {
            let stats = sync_manager.get_contract_stats();
            println!("📊 Contract Statistics:\n");
            
            for (key, value) in &stats {
                let display_key = key.replace('_', " ").replace("contracts", "contracts:");
                println!("   {}: {}", display_key, value);
            }
        }
        _ => {
            println!("Available contract commands: list, current, expiring, rollover, stats");
        }
    }
    Ok(())
}

async fn handle_historical_commands(matches: &ArgMatches, _sync_manager: &DataSyncManager) -> Result<()> {
    match matches.subcommand() {
        Some(("fetch", fetch_matches)) => {
            let symbol = fetch_matches.get_one::<String>("symbol").unwrap();
            let interval = fetch_matches.get_one::<String>("interval").unwrap();
            let days: u32 = fetch_matches.get_one::<String>("days")
                .unwrap()
                .parse()
                .unwrap_or(30);
            
            println!("📈 Fetching {} {} data for {} days back...", 
                interval, symbol, days);
            
            // For demo, we'd need to look up the instrument token
            // This is simplified for the example
            println!("(Would fetch historical data for {} - {} interval - {} days)", 
                symbol, interval, days);
            println!("Implementation would:");
            println!("  1. Look up current month contract for {}", symbol);
            println!("  2. Fetch {} candles for {} days", interval, days);
            println!("  3. Display OHLCV data with OI");
        }
        _ => {
            println!("Available historical commands: fetch");
        }
    }
    Ok(())
}

async fn handle_market_commands(_matches: &ArgMatches) -> Result<()> {
    println!("📊 Market Status:");
    
    if DataSyncManager::is_market_hours() {
        println!("   Status: 🟢 Market is OPEN");
    } else {
        println!("   Status: 🔴 Market is CLOSED");
    }
    
    println!("   Hours: Monday-Friday, 9:15 AM - 3:30 PM IST");
    
    let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
    let now_ist = chrono::Utc::now().with_timezone(&ist_offset);
    println!("   Current IST: {}", now_ist.format("%Y-%m-%d %H:%M:%S"));
    
    Ok(())
}
