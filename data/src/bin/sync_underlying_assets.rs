use anyhow::{Context, Result};
use clap::{Arg, Command};
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use matrix_mind_data::kite::instruments::{InstrumentManager, Instrument};
use matrix_mind_data::database::{Database, models::{UnderlyingAssetRepository, CreateUnderlyingAsset}};
use rust_decimal::Decimal;
use std::collections::{HashMap, HashSet};
use tracing::{info, warn, error, debug};
use chrono::{Utc, Duration};
use serde::{Serialize, Deserialize};

/// Sync statistics and report
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SyncReport {
    pub started_at: chrono::DateTime<Utc>,
    pub completed_at: Option<chrono::DateTime<Utc>>,
    pub duration_seconds: Option<f64>,
    pub total_fo_instruments: usize,
    pub unique_underlyings: usize,
    pub new_assets: usize,
    pub updated_assets: usize,
    pub deactivated_assets: usize,
    pub errors: Vec<String>,
    pub success: bool,
}

impl SyncReport {
    pub fn new() -> Self {
        Self {
            started_at: Utc::now(),
            completed_at: None,
            duration_seconds: None,
            total_fo_instruments: 0,
            unique_underlyings: 0,
            new_assets: 0,
            updated_assets: 0,
            deactivated_assets: 0,
            errors: Vec::new(),
            success: false,
        }
    }

    pub fn complete(&mut self) {
        let now = Utc::now();
        self.completed_at = Some(now);
        self.duration_seconds = Some((now - self.started_at).num_milliseconds() as f64 / 1000.0);
        self.success = self.errors.is_empty();
    }

    pub fn add_error(&mut self, error: String) {
        self.errors.push(error);
    }
}

/// Underlying asset data extracted from futures instruments
#[derive(Debug, Clone)]
pub struct UnderlyingData {
    pub symbol: String,
    pub name: String,
    pub asset_type: String,
    pub instrument_token: i64,
    pub exchange_token: i64,
    pub exchange: String,
    pub lot_size: i32,
    pub tick_size: Decimal,
}

/// Sync mode configuration
#[derive(Debug, Clone)]
pub enum SyncMode {
    Daily,      // Full sync with soft deletes
    Cleanup,    // Weekly cleanup of long-inactive assets
    DryRun,     // Test mode without database changes
}

/// Main sync manager
pub struct UnderlyingAssetsSyncManager {
    kite_auth: KiteAuth,
    instrument_manager: InstrumentManager,
    asset_repo: UnderlyingAssetRepository,
    mode: SyncMode,
}

impl UnderlyingAssetsSyncManager {
    pub async fn new(mode: SyncMode) -> Result<Self> {
        let config = load_config()?;
        
        // Initialize Kite authentication
        let kite_auth = KiteAuth::new(
            &config.kite.api_key,
            &config.kite.api_secret,
        );

        // Initialize instrument manager
        let instrument_manager = InstrumentManager::new();

        // Initialize database connection
        let database = Database::from_url(&config.database.timescale_url).await
            .context("Failed to connect to database")?;
        let asset_repo = UnderlyingAssetRepository::new(database.pool().clone());

        Ok(Self {
            kite_auth,
            instrument_manager,
            asset_repo,
            mode,
        })
    }

    /// Perform the main sync operation
    pub async fn perform_sync(&self) -> Result<SyncReport> {
        let mut report = SyncReport::new();
        
        info!("Starting underlying assets sync with mode: {:?}", self.mode);

        match self.mode {
            SyncMode::Daily => self.perform_daily_sync(&mut report).await?,
            SyncMode::Cleanup => self.perform_cleanup_sync(&mut report).await?,
            SyncMode::DryRun => self.perform_dry_run_sync(&mut report).await?,
        }

        report.complete();
        
        if report.success {
            info!("Sync completed successfully: {}", serde_json::to_string_pretty(&report)?);
        } else {
            error!("Sync completed with errors: {}", serde_json::to_string_pretty(&report)?);
        }

        Ok(report)
    }

    /// Daily sync: Full refresh with soft deletes
    async fn perform_daily_sync(&self, report: &mut SyncReport) -> Result<()> {
        // Step 1: Fetch latest F&O instruments from Kite
        info!("Fetching F&O instruments from Kite API...");
        let instruments = self.fetch_fo_instruments().await
            .map_err(|e| {
                let error_msg = format!("Failed to fetch F&O instruments: {}", e);
                report.add_error(error_msg.clone());
                anyhow::anyhow!(error_msg)
            })?;

        report.total_fo_instruments = instruments.len();
        info!("Fetched {} F&O instruments", instruments.len());

        // Step 2: Extract unique underlying assets
        info!("Extracting underlying assets from F&O instruments...");
        let underlying_assets = self.extract_underlying_assets(&instruments)?;
        report.unique_underlyings = underlying_assets.len();
        info!("Found {} unique underlying assets", underlying_assets.len());

        // Step 3: Get current database state
        info!("Fetching current database state...");
        let current_assets = self.asset_repo.get_all().await
            .context("Failed to fetch current assets from database")?;
        let current_symbols: HashSet<String> = current_assets.iter()
            .map(|a| a.symbol.clone())
            .collect();

        // Step 4: Mark all current assets as inactive first (soft delete approach)
        info!("Marking all current assets as inactive...");
        self.mark_all_inactive().await?;

        // Step 5: Upsert active underlying assets
        info!("Upserting {} underlying assets...", underlying_assets.len());
        for underlying in underlying_assets {
            match self.upsert_underlying_asset(&underlying, &current_symbols).await {
                Ok(is_new) => {
                    if is_new {
                        report.new_assets += 1;
                    } else {
                        report.updated_assets += 1;
                    }
                }
                Err(e) => {
                    let error_msg = format!("Failed to upsert asset {}: {}", underlying.symbol, e);
                    warn!("{}", error_msg);
                    report.add_error(error_msg);
                }
            }
        }

        // Step 6: Count deactivated assets
        let active_assets = self.asset_repo.get_active().await
            .context("Failed to count active assets")?;
        let deactivated_count = current_assets.len() - active_assets.len() + report.new_assets;
        report.deactivated_assets = deactivated_count;

        // Step 7: Log obsolete assets
        self.log_obsolete_assets().await?;

        Ok(())
    }

    /// Weekly cleanup: Remove long-inactive assets
    async fn perform_cleanup_sync(&self, _report: &mut SyncReport) -> Result<()> {
        info!("Performing weekly cleanup of long-inactive assets...");
        
        // Find assets inactive for more than 30 days
        let _cutoff_date = Utc::now() - Duration::days(30);
        
        // This would require adding last_seen_date column - for now just log
        warn!("Cleanup mode requires additional database columns (last_seen_date). Skipping for now.");
        
        Ok(())
    }

    /// Dry run: Test mode without database changes
    async fn perform_dry_run_sync(&self, report: &mut SyncReport) -> Result<()> {
        info!("Performing dry run sync (no database changes)...");
        
        // Fetch instruments but don't modify database
        let instruments = self.fetch_fo_instruments().await?;
        report.total_fo_instruments = instruments.len();
        
        let underlying_assets = self.extract_underlying_assets(&instruments)?;
        report.unique_underlyings = underlying_assets.len();
        
        info!("Dry run completed. Would process {} underlying assets from {} F&O instruments", 
              underlying_assets.len(), instruments.len());
        
        Ok(())
    }

    /// Fetch F&O instruments from Kite API
    async fn fetch_fo_instruments(&self) -> Result<Vec<Instrument>> {
        let config = load_config()?;
        
        // Validate access token
        let access_token = match config.kite.access_token {
            Some(token) => {
                match self.kite_auth.validate_access_token(&token).await {
                    Ok(true) => token,
                    _ => {
                        return Err(anyhow::anyhow!(
                            "Access token invalid. Please run: cargo run --bin auto_auth run"
                        ));
                    }
                }
            }
            None => {
                return Err(anyhow::anyhow!(
                    "No access token found. Please run: cargo run --bin auto_auth run"
                ));
            }
        };

        // Fetch instruments
        let instruments = self.instrument_manager
            .fetch_instruments(&config.kite.api_key, &access_token)
            .await
            .context("Failed to fetch instruments from Kite API")?;

        // Filter for F&O instruments only
        let fo_instrument_refs = self.instrument_manager.filter_fo_instruments(&instruments);
        let fo_instruments: Vec<Instrument> = fo_instrument_refs.into_iter().cloned().collect();

        Ok(fo_instruments)
    }

    /// Extract unique underlying assets from F&O instruments
    fn extract_underlying_assets(&self, instruments: &[Instrument]) -> Result<Vec<UnderlyingData>> {
        let mut underlying_map: HashMap<String, UnderlyingData> = HashMap::new();

        for instrument in instruments {
            // Extract underlying symbol from futures contract
            let underlying_symbol = self.extract_underlying_symbol(&instrument.tradingsymbol)?;
            
            // Skip if we already processed this underlying
            if underlying_map.contains_key(&underlying_symbol) {
                continue;
            }

            // Find the current month futures contract for this underlying
            if let Some(current_futures) = self.find_current_futures_contract(&underlying_symbol, instruments) {
                let asset_type = self.determine_asset_type(&underlying_symbol, instruments);
                
                let underlying_data = UnderlyingData {
                    symbol: underlying_symbol.clone(),
                    name: self.clean_instrument_name(&current_futures.name),
                    asset_type,
                    instrument_token: current_futures.instrument_token as i64,
                    exchange_token: current_futures.exchange_token as i64,
                    exchange: current_futures.exchange.clone(),
                    lot_size: current_futures.lot_size as i32,
                    tick_size: Decimal::from_f64_retain(current_futures.tick_size)
                        .unwrap_or(Decimal::new(5, 2)), // Default to 0.05
                };

                underlying_map.insert(underlying_symbol, underlying_data);
            }
        }

        Ok(underlying_map.into_values().collect())
    }

    /// Extract underlying symbol from futures trading symbol
    fn extract_underlying_symbol(&self, trading_symbol: &str) -> Result<String> {
        // Remove date/expiry suffixes from futures symbols
        // Examples: "RELIANCE25JULFUT" -> "RELIANCE"
        //          "NIFTY25JUL22000CE" -> "NIFTY"
        //          "360ONE25JULFUT" -> "360ONE"
        //          "BANKNIFTY25JULFUT" -> "BANKNIFTY"
        
        // Look for pattern: underlying + date pattern (25JUL, 25AUG, etc.)
        // Date patterns: \d{2}[A-Z]{3} (like 25JUL, 25AUG, 25SEP)
        
        // Find the position where the date pattern starts
        let mut underlying_end = trading_symbol.len();
        
        // Look for date patterns like "25JUL", "25AUG", etc.
        for i in 0..trading_symbol.len().saturating_sub(5) {
            let slice = &trading_symbol[i..i+5];
            // Check if this looks like a date pattern (2 digits + 3 letters)
            if slice.len() == 5 {
                let chars: Vec<char> = slice.chars().collect();
                if chars.len() == 5 && 
                   chars[0].is_ascii_digit() && 
                   chars[1].is_ascii_digit() && 
                   chars[2].is_ascii_alphabetic() && 
                   chars[3].is_ascii_alphabetic() && 
                   chars[4].is_ascii_alphabetic() {
                    underlying_end = i;
                    break;
                }
            }
        }
        
        let symbol = &trading_symbol[..underlying_end];
        
        if symbol.is_empty() {
            return Err(anyhow::anyhow!("Could not extract underlying symbol from: {}", trading_symbol));
        }
        
        Ok(symbol.to_string())
    }

    /// Find current month futures contract for an underlying
    fn find_current_futures_contract<'a>(&self, underlying: &str, instruments: &'a [Instrument]) -> Option<&'a Instrument> {
        let mut futures: Vec<&Instrument> = instruments
            .iter()
            .filter(|inst| {
                inst.instrument_type == "FUT" && 
                self.extract_underlying_symbol(&inst.tradingsymbol)
                    .map(|s| s == underlying)
                    .unwrap_or(false) &&
                inst.expiry.is_some()
            })
            .collect();

        // Sort by expiry date to get current month
        futures.sort_by(|a, b| {
            let default_expiry = String::new();
            let expiry_a = a.expiry.as_ref().unwrap_or(&default_expiry);
            let expiry_b = b.expiry.as_ref().unwrap_or(&default_expiry);
            expiry_a.cmp(expiry_b)
        });

        futures.first().copied()
    }

    /// Determine if underlying is EQUITY or INDEX
    fn determine_asset_type(&self, underlying_symbol: &str, instruments: &[Instrument]) -> String {
        // Check if an EQ instrument exists for this symbol
        let has_eq_instrument = instruments.iter().any(|inst| 
            inst.tradingsymbol == underlying_symbol && inst.instrument_type == "EQ");
        
        if has_eq_instrument {
            "EQUITY".to_string()
        } else {
            "INDEX".to_string()
        }
    }

    /// Clean instrument name for storage
    fn clean_instrument_name(&self, name: &str) -> String {
        name.trim().to_string()
    }

    /// Mark all assets as inactive
    async fn mark_all_inactive(&self) -> Result<()> {
        let affected_rows = self.asset_repo.mark_all_inactive().await
            .context("Failed to mark all assets as inactive")?;
        
        debug!("Marked {} assets as inactive", affected_rows);
        Ok(())
    }

    /// Upsert underlying asset
    async fn upsert_underlying_asset(
        &self, 
        underlying: &UnderlyingData, 
        existing_symbols: &HashSet<String>
    ) -> Result<bool> {
        let is_new = !existing_symbols.contains(&underlying.symbol);
        
        let create_asset = CreateUnderlyingAsset {
            symbol: underlying.symbol.clone(),
            name: underlying.name.clone(),
            asset_type: underlying.asset_type.clone(),
            instrument_token: underlying.instrument_token,
            exchange_token: underlying.exchange_token,
            exchange: underlying.exchange.clone(),
            lot_size: underlying.lot_size,
            tick_size: underlying.tick_size,
            is_active: true,
            // For now, set current month token to instrument token
            // These will be updated by a dedicated futures contract sync
            current_month_token: Some(underlying.instrument_token),
            next_month_token: None,
            far_month_token: None,
        };

        self.asset_repo.upsert(create_asset).await
            .context(format!("Failed to upsert asset: {}", underlying.symbol))?;

        Ok(is_new)
    }

    /// Log obsolete assets that are now inactive
    async fn log_obsolete_assets(&self) -> Result<()> {
        let inactive_assets = self.asset_repo.get_inactive().await
            .context("Failed to fetch inactive assets")?;

        if !inactive_assets.is_empty() {
            info!("Deactivated {} obsolete assets:", inactive_assets.len());
            for asset in inactive_assets.iter().take(10) { // Show first 10
                info!("  - {} ({})", asset.symbol, asset.name);
            }
            if inactive_assets.len() > 10 {
                info!("  ... and {} more", inactive_assets.len() - 10);
            }
        }

        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("matrix_mind_data=info".parse()?)
        )
        .init();

    // Parse command line arguments
    let matches = Command::new("sync_underlying_assets")
        .version("1.0")
        .about("Sync underlying assets for F&O trading from Kite Connect API")
        .arg(
            Arg::new("mode")
                .long("mode")
                .value_name("MODE")
                .help("Sync mode: daily, cleanup, or dry-run")
                .value_parser(["daily", "cleanup", "dry-run"])
                .default_value("daily")
        )
        .arg(
            Arg::new("verbose")
                .short('v')
                .long("verbose")
                .help("Enable verbose logging")
                .action(clap::ArgAction::SetTrue)
        )
        .get_matches();

    // Parse sync mode
    let mode = match matches.get_one::<String>("mode").unwrap().as_str() {
        "daily" => SyncMode::Daily,
        "cleanup" => SyncMode::Cleanup,
        "dry-run" => SyncMode::DryRun,
        _ => SyncMode::Daily,
    };

    // Set verbose logging if requested
    if matches.get_flag("verbose") {
        std::env::set_var("RUST_LOG", "debug");
    }

    info!("Starting underlying assets sync binary");
    info!("Mode: {:?}", mode);

    // Create sync manager and perform sync
    match UnderlyingAssetsSyncManager::new(mode).await {
        Ok(sync_manager) => {
            match sync_manager.perform_sync().await {
                Ok(report) => {
                    if report.success {
                        info!("Sync completed successfully");
                        std::process::exit(0);
                    } else {
                        error!("Sync completed with {} errors", report.errors.len());
                        for error in &report.errors {
                            error!("  - {}", error);
                        }
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    error!("Sync failed: {:?}", e);
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            error!("Failed to initialize sync manager: {:?}", e);
            std::process::exit(1);
        }
    }
}
