use anyhow::{Context, Result};
use chrono::{Utc, NaiveDate, Duration};
use clap::{Arg, Command};
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use matrix_mind_data::kite::historical::HistoricalDataManager;
use matrix_mind_data::database::{
    Database,
    models::{UnderlyingAssetRepository, HistoricalDataRepository, CreateHistoricalData},
};
use serde::{Serialize, Deserialize};
use std::collections::HashMap;
use tokio::time::{sleep, Duration as TokioDuration};
use tokio::sync::Semaphore;
use tracing::{info, warn, error, debug};
use std::sync::Arc;

/// Incremental sync statistics
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct IncrementalSyncReport {
    pub started_at: chrono::DateTime<Utc>,
    pub completed_at: Option<chrono::DateTime<Utc>>,
    pub duration_seconds: Option<f64>,
    pub total_assets_processed: usize,
    pub assets_with_gaps: usize,
    pub assets_up_to_date: usize,
    pub total_candles_fetched: usize,
    pub total_candles_stored: usize,
    pub errors: Vec<String>,
    pub success: bool,
    pub asset_details: Vec<AssetSyncDetail>,
}

/// Details for each asset sync
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AssetSyncDetail {
    pub symbol: String,
    pub instrument_token: i64,
    pub last_date_in_db: Option<String>,
    pub sync_from_date: String,
    pub sync_to_date: String,
    pub candles_fetched: usize,
    pub candles_stored: usize,
    pub status: String, // "success", "up_to_date", "error"
    pub error_message: Option<String>,
}

impl IncrementalSyncReport {
    pub fn new() -> Self {
        Self {
            started_at: Utc::now(),
            completed_at: None,
            duration_seconds: None,
            total_assets_processed: 0,
            assets_with_gaps: 0,
            assets_up_to_date: 0,
            total_candles_fetched: 0,
            total_candles_stored: 0,
            errors: Vec::new(),
            success: false,
            asset_details: Vec::new(),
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

/// Configuration for incremental sync
#[derive(Debug, Clone)]
pub struct IncrementalSyncConfig {
    pub interval: String,           // "day", "minute", "5minute", etc.
    pub max_concurrent_assets: usize, // Parallel processing limit
    pub api_delay_ms: u64,          // Delay between API calls
    pub batch_delay_ms: u64,        // Delay between asset batches
    pub retry_attempts: u32,        // Retry failed requests
    pub retry_delay_ms: u64,        // Delay between retries
    pub include_weekends: bool,     // Fetch weekend data (for crypto/international)
    pub max_days_per_request: i64,  // Kite API limit (2000 days max)
}

impl Default for IncrementalSyncConfig {
    fn default() -> Self {
        Self {
            interval: "day".to_string(),
            max_concurrent_assets: 5,
            api_delay_ms: 300,
            batch_delay_ms: 1000,
            retry_attempts: 3,
            retry_delay_ms: 2000,
            include_weekends: false,
            max_days_per_request: 1900, // Leave buffer under 2000 limit
        }
    }
}

/// Incremental Historical Data Sync Manager
pub struct IncrementalHistoricalSyncManager {
    kite_auth: KiteAuth,
    historical_manager: HistoricalDataManager,
    asset_repo: UnderlyingAssetRepository,
    historical_repo: HistoricalDataRepository,
    api_semaphore: Arc<Semaphore>,
    config: IncrementalSyncConfig,
}

impl IncrementalHistoricalSyncManager {
    pub async fn new(config: IncrementalSyncConfig) -> Result<Self> {
        let app_config = load_config()?;
        
        // Initialize Kite authentication
        let kite_auth = KiteAuth::new(
            &app_config.kite.api_key,
            &app_config.kite.api_secret,
        );

        // Initialize historical data manager
        let historical_manager = HistoricalDataManager::new();

        // Initialize database connection
        let database = Database::from_url(&app_config.database.timescale_url).await
            .context("Failed to connect to database")?;
        
        let asset_repo = UnderlyingAssetRepository::new(database.pool().clone());
        let historical_repo = HistoricalDataRepository::new(database.pool().clone());

        // Create semaphore for rate limiting
        let api_semaphore = Arc::new(Semaphore::new(config.max_concurrent_assets));

        Ok(Self {
            kite_auth,
            historical_manager,
            asset_repo,
            historical_repo,
            api_semaphore,
            config,
        })
    }

    /// Perform incremental sync for all assets
    pub async fn perform_incremental_sync(&self) -> Result<IncrementalSyncReport> {
        let mut report = IncrementalSyncReport::new();
        
        info!("🚀 Starting incremental historical data sync");
        info!("⚙️ Config: interval={}, max_concurrent={}, api_delay={}ms", 
              self.config.interval, self.config.max_concurrent_assets, self.config.api_delay_ms);

        // Validate access token
        let app_config = load_config()?;
        let access_token = self.validate_access_token(&app_config).await?;

        // Get all active assets
        let active_assets = self.asset_repo.get_active().await
            .context("Failed to fetch active assets")?;
        
        info!("📊 Found {} active assets to sync", active_assets.len());
        report.total_assets_processed = active_assets.len();

        // Get last dates for all assets
        info!("🔍 Checking last data dates for all assets...");
        let last_dates = self.get_last_dates_for_assets(&active_assets).await?;

        // Calculate today's date
        let today = Utc::now().naive_utc().date();
        let today_str = today.format("%Y-%m-%d").to_string();

        // Process assets in parallel with rate limiting
        let mut handles = Vec::new();
        
        for asset in active_assets {
            let permit = Arc::clone(&self.api_semaphore);
            let historical_manager = self.historical_manager.clone();
            let historical_repo = self.historical_repo.clone();
            let config = self.config.clone();
            let api_key = app_config.kite.api_key.clone();
            let access_token = access_token.clone();
            let today_str = today_str.clone();
            let last_date = last_dates.get(&asset.instrument_token).cloned();

            let handle = tokio::spawn(async move {
                let _permit = permit.acquire().await.unwrap();
                
                Self::sync_asset_incremental(
                    &historical_manager,
                    &historical_repo,
                    &config,
                    &api_key,
                    &access_token,
                    &asset,
                    last_date,
                    &today_str,
                ).await
            });

            handles.push(handle);

            // Small delay between spawning tasks
            sleep(TokioDuration::from_millis(50)).await;
        }

        // Collect results
        info!("⏳ Waiting for all assets to complete...");
        for handle in handles {
            match handle.await {
                Ok(asset_detail) => {
                    match &asset_detail.status[..] {
                        "success" => {
                            report.assets_with_gaps += 1;
                            report.total_candles_fetched += asset_detail.candles_fetched;
                            report.total_candles_stored += asset_detail.candles_stored;
                        }
                        "up_to_date" => {
                            report.assets_up_to_date += 1;
                        }
                        "error" => {
                            if let Some(error_msg) = &asset_detail.error_message {
                                report.add_error(format!("{}: {}", asset_detail.symbol, error_msg));
                            }
                        }
                        _ => {}
                    }
                    report.asset_details.push(asset_detail);
                }
                Err(e) => {
                    report.add_error(format!("Task join error: {}", e));
                }
            }
        }

        report.complete();
        
        // Log final statistics
        if report.success {
            info!("✅ Incremental sync completed successfully!");
        } else {
            warn!("⚠️ Incremental sync completed with {} errors", report.errors.len());
        }

        info!("📊 Final Statistics:");
        info!("   📁 Total Assets: {}", report.total_assets_processed);
        info!("   ✅ Assets with Gaps Filled: {}", report.assets_with_gaps);
        info!("   📅 Assets Up-to-Date: {}", report.assets_up_to_date);
        info!("   📈 Total Candles Fetched: {}", report.total_candles_fetched);
        info!("   💾 Total Candles Stored: {}", report.total_candles_stored);
        info!("   ⏱️ Duration: {:.2} seconds", report.duration_seconds.unwrap_or(0.0));

        if !report.errors.is_empty() {
            warn!("❌ Errors encountered:");
            for error in &report.errors {
                warn!("   • {}", error);
            }
        }

        Ok(report)
    }

    /// Validate access token
    async fn validate_access_token(&self, config: &matrix_mind_data::config::AppConfig) -> Result<String> {
        let access_token = config.kite.access_token.as_ref()
            .context("No access token found. Please run: cargo run --bin auto_auth run")?;

        match self.kite_auth.validate_access_token(access_token).await {
            Ok(true) => {
                info!("✅ Access token validated");
                Ok(access_token.clone())
            }
            _ => {
                Err(anyhow::anyhow!("Access token invalid. Please run: cargo run --bin auto_auth run"))
            }
        }
    }

    /// Get last data dates for all assets
    async fn get_last_dates_for_assets(
        &self,
        assets: &[matrix_mind_data::database::models::UnderlyingAsset],
    ) -> Result<HashMap<i64, NaiveDate>> {
        let mut last_dates = HashMap::new();

        for asset in assets {
            match self.historical_repo
                .get_last_timestamp(asset.instrument_token, &self.config.interval)
                .await
            {
                Ok(Some(timestamp)) => {
                    last_dates.insert(asset.instrument_token, timestamp.date_naive());
                    debug!("📅 {}: last data on {}", asset.symbol, timestamp.date_naive());
                }
                Ok(None) => {
                    debug!("📅 {}: no historical data found", asset.symbol);
                }
                Err(e) => {
                    warn!("Failed to get last date for {}: {}", asset.symbol, e);
                }
            }
        }

        info!("🔍 Found existing data for {}/{} assets", last_dates.len(), assets.len());
        Ok(last_dates)
    }

    /// Sync single asset incrementally
    async fn sync_asset_incremental(
        historical_manager: &HistoricalDataManager,
        historical_repo: &HistoricalDataRepository,
        config: &IncrementalSyncConfig,
        api_key: &str,
        access_token: &str,
        asset: &matrix_mind_data::database::models::UnderlyingAsset,
        last_date: Option<NaiveDate>,
        today_str: &str,
    ) -> AssetSyncDetail {
        let mut detail = AssetSyncDetail {
            symbol: asset.symbol.clone(),
            instrument_token: asset.instrument_token,
            last_date_in_db: last_date.map(|d| d.format("%Y-%m-%d").to_string()),
            sync_from_date: "".to_string(),
            sync_to_date: today_str.to_string(),
            candles_fetched: 0,
            candles_stored: 0,
            status: "unknown".to_string(),
            error_message: None,
        };

        // Determine sync start date
        let sync_from_date = match last_date {
            Some(date) => date, // Start from last date (inclusive)
            None => {
                // No data exists, start from 30 days ago for initial sync
                let start_date = Utc::now().naive_utc().date() - Duration::days(30);
                debug!("📅 {}: No existing data, starting from {}", asset.symbol, start_date);
                start_date
            }
        };

        detail.sync_from_date = sync_from_date.format("%Y-%m-%d").to_string();

        // Check if sync is needed
        let today = Utc::now().naive_utc().date();
        if let Some(last) = last_date {
            if last >= today {
                detail.status = "up_to_date".to_string();
                debug!("✅ {}: Already up-to-date (last: {})", asset.symbol, last);
                return detail;
            }
        }

        // Calculate days to sync
        let days_to_sync = (today - sync_from_date).num_days();
        if days_to_sync <= 0 {
            detail.status = "up_to_date".to_string();
            debug!("✅ {}: No gap to fill", asset.symbol);
            return detail;
        }

        info!("🔄 {}: Syncing {} days from {} to {}", 
              asset.symbol, days_to_sync, sync_from_date, today);

        // Chunk the request if it exceeds API limits
        let chunks = Self::create_date_chunks(sync_from_date, today, config.max_days_per_request);
        
        for (chunk_start, chunk_end) in chunks {
            let from_str = chunk_start.format("%Y-%m-%d").to_string();
            let to_str = chunk_end.format("%Y-%m-%d").to_string();

            debug!("📦 {}: Fetching chunk {} to {}", asset.symbol, from_str, to_str);

            // Fetch data with retries
            let mut attempts = 0;
            let mut fetch_success = false;

            while attempts < config.retry_attempts && !fetch_success {
                attempts += 1;

                match historical_manager.fetch_historical_data_as_models(
                    api_key,
                    access_token,
                    asset.instrument_token,
                    &config.interval,
                    &from_str,
                    &to_str,
                    &asset.symbol,
                    &asset.exchange,
                    true, // include OI
                ).await {
                    Ok(candles) => {
                        detail.candles_fetched += candles.len();
                        
                        if !candles.is_empty() {
                            // Convert to CreateHistoricalData format
                            let create_data: Vec<CreateHistoricalData> = candles.into_iter()
                                .map(|candle| CreateHistoricalData {
                                    instrument_token: asset.instrument_token,
                                    symbol: asset.symbol.clone(),
                                    exchange: asset.exchange.clone(),
                                    interval: config.interval.clone(),
                                    timestamp: candle.timestamp,
                                    open: candle.open,
                                    high: candle.high,
                                    low: candle.low,
                                    close: candle.close,
                                    volume: candle.volume,
                                    oi: candle.oi,
                                })
                                .collect();

                            // Store in database
                            match historical_repo.bulk_insert(&create_data).await {
                                Ok(rows_affected) => {
                                    detail.candles_stored += rows_affected as usize;
                                    debug!("💾 {}: Stored {} candles for chunk", asset.symbol, rows_affected);
                                    fetch_success = true;
                                }
                                Err(e) => {
                                    let error_msg = format!("Database insert failed: {}", e);
                                    warn!("❌ {}: {}", asset.symbol, error_msg);
                                    detail.error_message = Some(error_msg);
                                    break;
                                }
                            }
                        } else {
                            debug!("📊 {}: No data returned for chunk {} to {}", asset.symbol, from_str, to_str);
                            fetch_success = true; // Empty response is not an error
                        }
                    }
                    Err(e) => {
                        let error_msg = format!("API fetch failed (attempt {}): {}", attempts, e);
                        warn!("❌ {}: {}", asset.symbol, error_msg);
                        
                        if attempts == config.retry_attempts {
                            detail.error_message = Some(error_msg);
                            break;
                        } else {
                            // Wait before retry
                            sleep(TokioDuration::from_millis(config.retry_delay_ms)).await;
                        }
                    }
                }
            }

            if !fetch_success {
                detail.status = "error".to_string();
                return detail;
            }

            // Rate limiting between chunks
            sleep(TokioDuration::from_millis(config.api_delay_ms)).await;
        }

        if detail.error_message.is_none() {
            detail.status = "success".to_string();
            info!("✅ {}: Sync completed - {} candles fetched, {} stored", 
                  asset.symbol, detail.candles_fetched, detail.candles_stored);
        } else {
            detail.status = "error".to_string();
        }

        detail
    }

    /// Create date chunks for large date ranges
    fn create_date_chunks(start_date: NaiveDate, end_date: NaiveDate, max_days: i64) -> Vec<(NaiveDate, NaiveDate)> {
        let mut chunks = Vec::new();
        let mut current_start = start_date;

        while current_start <= end_date {
            let chunk_end = std::cmp::min(current_start + Duration::days(max_days - 1), end_date);
            chunks.push((current_start, chunk_end));
            current_start = chunk_end + Duration::days(1);
        }

        chunks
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
    let matches = Command::new("incremental_historical_sync")
        .version("1.0")
        .about("Incremental historical data sync - fills gaps from last data date to today")
        .arg(
            Arg::new("interval")
                .long("interval")
                .value_name("INTERVAL")
                .help("Data interval to sync")
                .value_parser(["minute", "5minute", "15minute", "30minute", "day"])
                .default_value("day")
        )
        .arg(
            Arg::new("concurrent")
                .long("concurrent")
                .value_name("COUNT")
                .help("Maximum concurrent assets to process")
                .default_value("5")
        )
        .arg(
            Arg::new("delay")
                .long("delay")
                .value_name("MS")
                .help("Delay between API calls in milliseconds")
                .default_value("300")
        )
        .arg(
            Arg::new("dry-run")
                .long("dry-run")
                .help("Show what would be synced without making changes")
                .action(clap::ArgAction::SetTrue)
        )
        .arg(
            Arg::new("verbose")
                .short('v')
                .long("verbose")
                .help("Enable verbose logging")
                .action(clap::ArgAction::SetTrue)
        )
        .get_matches();

    // Parse configuration
    let mut config = IncrementalSyncConfig::default();
    config.interval = matches.get_one::<String>("interval").unwrap().clone();
    config.max_concurrent_assets = matches.get_one::<String>("concurrent")
        .unwrap().parse().unwrap_or(5);
    config.api_delay_ms = matches.get_one::<String>("delay")
        .unwrap().parse().unwrap_or(300);

    // Set verbose logging if requested
    if matches.get_flag("verbose") {
        std::env::set_var("RUST_LOG", "debug");
    }

    let dry_run = matches.get_flag("dry-run");

    info!("🚀 Starting incremental historical data sync");
    info!("⚙️ Interval: {}", config.interval);
    info!("⚙️ Max Concurrent: {}", config.max_concurrent_assets);
    info!("⚙️ API Delay: {}ms", config.api_delay_ms);
    if dry_run {
        info!("🧪 DRY RUN MODE - No data will be modified");
    }

    // Create sync manager and perform sync
    match IncrementalHistoricalSyncManager::new(config).await {
        Ok(sync_manager) => {
            if dry_run {
                info!("🧪 Dry run mode - would perform incremental sync");
                info!("✅ Dry run completed");
                std::process::exit(0);
            } else {
                match sync_manager.perform_incremental_sync().await {
                    Ok(report) => {
                        if report.success {
                            info!("🎉 Incremental sync completed successfully!");
                            std::process::exit(0);
                        } else {
                            error!("❌ Incremental sync completed with {} errors", report.errors.len());
                            for error in &report.errors {
                                error!("   • {}", error);
                            }
                            std::process::exit(1);
                        }
                    }
                    Err(e) => {
                        error!("❌ Incremental sync failed: {:?}", e);
                        std::process::exit(1);
                    }
                }
            }
        }
        Err(e) => {
            error!("❌ Failed to initialize sync manager: {:?}", e);
            std::process::exit(1);
        }
    }
}
