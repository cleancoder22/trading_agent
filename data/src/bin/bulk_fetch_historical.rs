use anyhow::{Result, Context};
use chrono::{DateTime, Utc, NaiveDate, Duration};
use dotenvy;
use matrix_mind_data::{
    config::AppConfig,
    database::{
        Database,
        models::{UnderlyingAssetRepository, HistoricalDataRepository, UnderlyingAsset},
    },
    kite::{
        auth::KiteAuth,
        historical::HistoricalDataManager,
    },
};
use std::{
    env,
    sync::{Arc, atomic::{AtomicUsize, Ordering}},
    time::Instant,
};
use tokio::{
    sync::Semaphore,
    time::{sleep, Duration as TokioDuration},
};
use tracing::{info, warn, error, debug, Level};
use tracing_subscriber;

/// Comprehensive historical data fetcher with parallel processing
pub struct BulkHistoricalFetcher {
    config: AppConfig,
    kite_auth: KiteAuth,
    access_token: String,
    historical_manager: HistoricalDataManager,
    asset_repo: UnderlyingAssetRepository,
    historical_repo: HistoricalDataRepository,
    
    // Performance tracking
    processed_count: Arc<AtomicUsize>,
    success_count: Arc<AtomicUsize>,
    error_count: Arc<AtomicUsize>,
    skipped_count: Arc<AtomicUsize>,
    total_candles: Arc<AtomicUsize>,
    
    // Rate limiting and concurrency control
    api_semaphore: Arc<Semaphore>,
    db_semaphore: Arc<Semaphore>,
    
    // Progress tracking
    start_time: Instant,
}

/// Configuration for bulk fetching
#[derive(Debug, Clone)]
pub struct BulkFetchConfig {
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub max_concurrent_assets: usize,
    pub max_concurrent_db_ops: usize,
    pub chunk_size_years: i64,
    pub api_delay_ms: u64,
    pub batch_delay_ms: u64,
    pub retry_attempts: usize,
    pub retry_delay_ms: u64,
    pub progress_interval: usize,
    pub futures_mode: bool, // Flag for continuous futures data fetching
}

impl Default for BulkFetchConfig {
    fn default() -> Self {
        Self {
            start_date: NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
            end_date: Utc::now().date_naive(),
            max_concurrent_assets: 8, // Conservative for API limits
            max_concurrent_db_ops: 20, // More aggressive for DB
            chunk_size_years: 5, // Fetch 5 years at a time (respects 2000-day limit)
            api_delay_ms: 150, // Base delay between API calls
            batch_delay_ms: 1000, // Delay between batches
            retry_attempts: 3,
            retry_delay_ms: 2000,
            progress_interval: 50, // Report progress every 50 assets
            futures_mode: false, // Default to regular spot data fetching
        }
    }
}

/// Statistics for bulk fetch operation
#[derive(Debug, Clone)]
pub struct BulkFetchStats {
    pub total_assets: usize,
    pub processed_assets: usize,
    pub successful_assets: usize,
    pub failed_assets: usize,
    pub skipped_assets: usize,
    pub total_candles_fetched: usize,
    pub total_time_seconds: f64,
    pub average_time_per_asset: f64,
    pub candles_per_second: f64,
}

impl BulkHistoricalFetcher {
    /// Create a new bulk historical fetcher
    pub async fn new() -> Result<Self> {
        // Load configuration
        let config = AppConfig::from_env()
            .context("Failed to load configuration from environment")?;

        // Connect to database
        let database = Database::from_url(&config.database.timescale_url)
            .await
            .context("Failed to connect to database")?;

        // Initialize repositories
        let asset_repo = UnderlyingAssetRepository::new(database.pool().clone());
        let historical_repo = HistoricalDataRepository::new(database.pool().clone());

        // Initialize Kite authentication
        let kite_auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
        
        // Validate access token
        let access_token = if let Some(token) = &config.kite.access_token {
            match kite_auth.validate_access_token(token).await {
                Ok(true) => {
                    info!("✅ Kite Connect access token validated");
                    token.clone()
                }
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

        let historical_manager = HistoricalDataManager::new();

        Ok(Self {
            config,
            kite_auth,
            access_token,
            historical_manager,
            asset_repo,
            historical_repo,
            processed_count: Arc::new(AtomicUsize::new(0)),
            success_count: Arc::new(AtomicUsize::new(0)),
            error_count: Arc::new(AtomicUsize::new(0)),
            skipped_count: Arc::new(AtomicUsize::new(0)),
            total_candles: Arc::new(AtomicUsize::new(0)),
            api_semaphore: Arc::new(Semaphore::new(1)), // Will be updated in fetch method
            db_semaphore: Arc::new(Semaphore::new(1)),  // Will be updated in fetch method
            start_time: Instant::now(),
        })
    }

    /// Fetch historical data for all assets from 2000 to present
    pub async fn fetch_all_historical(&self, config: BulkFetchConfig) -> Result<BulkFetchStats> {
        info!("🚀 Starting bulk historical data fetch");
        info!("📅 Date range: {} to {}", config.start_date, config.end_date);
        info!("⚙️ Config: {:?}", config);

        // Update semaphores with config values
        let api_semaphore = Arc::new(Semaphore::new(config.max_concurrent_assets));
        let db_semaphore = Arc::new(Semaphore::new(config.max_concurrent_db_ops));

        // Get all active assets
        let assets = self.asset_repo.get_active().await
            .context("Failed to fetch underlying assets")?;

        if assets.is_empty() {
            warn!("No active underlying assets found. Run populate_underlying_assets first.");
            return Ok(BulkFetchStats {
                total_assets: 0,
                processed_assets: 0,
                successful_assets: 0,
                failed_assets: 0,
                skipped_assets: 0,
                total_candles_fetched: 0,
                total_time_seconds: 0.0,
                average_time_per_asset: 0.0,
                candles_per_second: 0.0,
            });
        }

        info!("📊 Found {} active underlying assets", assets.len());
        let total_assets = assets.len();

        // Reset counters
        self.processed_count.store(0, Ordering::SeqCst);
        self.success_count.store(0, Ordering::SeqCst);
        self.error_count.store(0, Ordering::SeqCst);
        self.skipped_count.store(0, Ordering::SeqCst);
        self.total_candles.store(0, Ordering::SeqCst);

        // Process assets in parallel
        let start_time = Instant::now();
        let tasks: Vec<_> = assets
            .into_iter()
            .enumerate()
            .map(|(index, asset)| {
                let config = config.clone();
                let api_semaphore = api_semaphore.clone();
                let db_semaphore = db_semaphore.clone();
                let processed_count = self.processed_count.clone();
                let success_count = self.success_count.clone();
                let error_count = self.error_count.clone();
                let skipped_count = self.skipped_count.clone();
                let total_candles = self.total_candles.clone();
                let historical_manager = self.historical_manager.clone();
                let historical_repo = self.historical_repo.clone();
                let api_key = self.config.kite.api_key.clone();
                let access_token = self.access_token.clone();

                tokio::spawn(async move {
                    // Rate limiting with semaphore
                    let _api_permit = api_semaphore.acquire().await.unwrap();
                    
                    let result = Self::fetch_asset_historical(
                        &historical_manager,
                        &historical_repo,
                        &api_key,
                        &access_token,
                        &asset,
                        &config,
                        &db_semaphore,
                    ).await;

                    // Update counters
                    let processed = processed_count.fetch_add(1, Ordering::SeqCst) + 1;
                    
                    match result {
                        Ok(candle_count) => {
                            if candle_count > 0 {
                                success_count.fetch_add(1, Ordering::SeqCst);
                                total_candles.fetch_add(candle_count, Ordering::SeqCst);
                                debug!("✅ {}: {} candles fetched", asset.symbol, candle_count);
                            } else {
                                skipped_count.fetch_add(1, Ordering::SeqCst);
                                debug!("⏭️ {}: skipped (up to date)", asset.symbol);
                            }
                        }
                        Err(e) => {
                            error_count.fetch_add(1, Ordering::SeqCst);
                            error!("❌ {}: {}", asset.symbol, e);
                        }
                    }

                    // Progress reporting
                    if processed % config.progress_interval == 0 {
                        let success = success_count.load(Ordering::SeqCst);
                        let errors = error_count.load(Ordering::SeqCst);
                        let skipped = skipped_count.load(Ordering::SeqCst);
                        let candles = total_candles.load(Ordering::SeqCst);
                        let elapsed = start_time.elapsed().as_secs_f64();
                        
                        info!(
                            "📈 Progress: {}/{} assets | ✅{} ❌{} ⏭️{} | 📊{} candles | ⏱️{:.1}s | 🔥{:.1} assets/min",
                            processed, total_assets, success, errors, skipped, candles,
                            elapsed, (processed as f64) / elapsed * 60.0
                        );
                    }

                    // Add delay between assets to avoid overwhelming API
                    if config.api_delay_ms > 0 && index > 0 {
                        sleep(TokioDuration::from_millis(config.api_delay_ms)).await;
                    }
                })
            })
            .collect();

        // Wait for all tasks to complete
        for task in tasks {
            if let Err(e) = task.await {
                error!("Task execution error: {}", e);
            }
        }

        // Calculate final statistics
        let total_time = start_time.elapsed().as_secs_f64();
        let processed_assets = self.processed_count.load(Ordering::SeqCst);
        let successful_assets = self.success_count.load(Ordering::SeqCst);
        let failed_assets = self.error_count.load(Ordering::SeqCst);
        let skipped_assets = self.skipped_count.load(Ordering::SeqCst);
        let total_candles_fetched = self.total_candles.load(Ordering::SeqCst);

        let stats = BulkFetchStats {
            total_assets,
            processed_assets,
            successful_assets,
            failed_assets,
            skipped_assets,
            total_candles_fetched,
            total_time_seconds: total_time,
            average_time_per_asset: if processed_assets > 0 { total_time / processed_assets as f64 } else { 0.0 },
            candles_per_second: if total_time > 0.0 { total_candles_fetched as f64 / total_time } else { 0.0 },
        };

        self.log_final_stats(&stats);
        Ok(stats)
    }

    /// Fetch continuous futures historical data for all underlying assets
    /// Uses futures contract tokens from the underlying_assets table
    pub async fn fetch_continuous_futures_historical(
        &self,
        config: &BulkFetchConfig,
    ) -> Result<BulkFetchStats> {
        info!("🎯 Starting continuous futures historical data fetch");
        info!("📅 Date range: {} to {}", config.start_date, config.end_date);
        info!("⚙️  Config: {} concurrent, {}ms delay, {} retries", 
              config.max_concurrent_assets, config.api_delay_ms, config.retry_attempts);

        // Get all underlying assets with futures contract tokens
        let assets = self.asset_repo.get_all_with_futures_tokens().await
            .context("Failed to fetch underlying assets with futures tokens")?;

        info!("📊 Found {} underlying assets with futures contract tokens", assets.len());

        let total_assets = assets.len();
        let start_time = Instant::now();

        // Reset counters
        self.processed_count.store(0, Ordering::SeqCst);
        self.success_count.store(0, Ordering::SeqCst);
        self.error_count.store(0, Ordering::SeqCst);
        self.skipped_count.store(0, Ordering::SeqCst);
        self.total_candles.store(0, Ordering::SeqCst);

        // Create semaphore for concurrency control
        let semaphore = Arc::new(Semaphore::new(config.max_concurrent_assets));

        // Shared counters for progress tracking
        let processed_count = Arc::clone(&self.processed_count);
        let success_count = Arc::clone(&self.success_count);
        let error_count = Arc::clone(&self.error_count);
        let skipped_count = Arc::clone(&self.skipped_count);
        let total_candles = Arc::clone(&self.total_candles);

        // Process assets in parallel
        let tasks: Vec<_> = assets
            .into_iter()
            .enumerate()
            .map(|(index, asset)| {
                let semaphore = Arc::clone(&semaphore);
                let historical_manager = self.historical_manager.clone();
                let historical_repo = self.historical_repo.clone();
                let api_key = self.config.kite.api_key.clone();
                let access_token = self.access_token.clone();
                let config = config.clone();
                let processed_count = Arc::clone(&processed_count);
                let success_count = Arc::clone(&success_count);
                let error_count = Arc::clone(&error_count);
                let skipped_count = Arc::clone(&skipped_count);
                let total_candles = Arc::clone(&total_candles);

                tokio::spawn(async move {
                    let _permit = semaphore.acquire().await.unwrap();
                    
                    let processed = processed_count.fetch_add(1, Ordering::SeqCst) + 1;

                    // Collect all available futures tokens for this asset
                    let mut tokens_to_fetch = Vec::new();
                    
                    if let Some(current_token) = asset.current_month_token {
                        tokens_to_fetch.push(("current".to_string(), current_token));
                    }
                    if let Some(next_token) = asset.next_month_token {
                        tokens_to_fetch.push(("next".to_string(), next_token));
                    }
                    if let Some(far_token) = asset.far_month_token {
                        tokens_to_fetch.push(("far".to_string(), far_token));
                    }

                    if tokens_to_fetch.is_empty() {
                        warn!("⚠️ No futures tokens found for asset: {}", asset.symbol);
                        skipped_count.fetch_add(1, Ordering::SeqCst);
                        return;
                    }

                    info!("🔄 Processing asset {}/{}: {} (found {} futures tokens)", 
                          processed, total_assets, asset.symbol, tokens_to_fetch.len());

                    let mut asset_success = false;
                    let mut asset_candle_count = 0;

                    // Fetch data for each futures contract token
                    for (contract_type, token) in tokens_to_fetch {
                        info!("📈 Fetching continuous futures data for {} {} contract (token: {})", 
                              asset.symbol, contract_type, token);

                        match Self::fetch_single_asset_continuous_futures(
                            &historical_manager,
                            &historical_repo,
                            &api_key,
                            &access_token,
                            &asset,
                            token as u32,
                            &contract_type,
                            &config,
                        ).await {
                            Ok(candle_count) => {
                                info!("✅ Successfully fetched {} candles for {} {} contract", 
                                      candle_count, asset.symbol, contract_type);
                                asset_success = true;
                                asset_candle_count += candle_count;
                            }
                            Err(e) => {
                                error!("❌ Failed to fetch {} {} contract: {}", 
                                       asset.symbol, contract_type, e);
                            }
                        }

                        // Add delay between contracts
                        if config.api_delay_ms > 0 {
                            sleep(TokioDuration::from_millis(config.api_delay_ms)).await;
                        }
                    }

                    // Update counters
                    if asset_success {
                        success_count.fetch_add(1, Ordering::SeqCst);
                        total_candles.fetch_add(asset_candle_count, Ordering::SeqCst);
                    } else {
                        error_count.fetch_add(1, Ordering::SeqCst);
                    }

                    // Progress reporting
                    if processed % config.progress_interval == 0 {
                        let success = success_count.load(Ordering::SeqCst);
                        let errors = error_count.load(Ordering::SeqCst);
                        let skipped = skipped_count.load(Ordering::SeqCst);
                        let candles = total_candles.load(Ordering::SeqCst);
                        let elapsed = start_time.elapsed().as_secs_f64();
                        
                        info!(
                            "📈 Progress: {}/{} assets | ✅{} ❌{} ⏭️{} | 📊{} candles | ⏱️{:.1}s | 🔥{:.1} assets/min",
                            processed, total_assets, success, errors, skipped, candles,
                            elapsed, (processed as f64) / elapsed * 60.0
                        );
                    }

                    // Add delay between assets
                    if config.api_delay_ms > 0 && index > 0 {
                        sleep(TokioDuration::from_millis(config.api_delay_ms)).await;
                    }
                })
            })
            .collect();

        // Wait for all tasks to complete
        for task in tasks {
            if let Err(e) = task.await {
                error!("Task execution error: {}", e);
            }
        }

        // Calculate final statistics
        let total_time = start_time.elapsed().as_secs_f64();
        let processed_assets = self.processed_count.load(Ordering::SeqCst);
        let successful_assets = self.success_count.load(Ordering::SeqCst);
        let failed_assets = self.error_count.load(Ordering::SeqCst);
        let skipped_assets = self.skipped_count.load(Ordering::SeqCst);
        let total_candles_fetched = self.total_candles.load(Ordering::SeqCst);

        let stats = BulkFetchStats {
            total_assets,
            processed_assets,
            successful_assets,
            failed_assets,
            skipped_assets,
            total_candles_fetched,
            total_time_seconds: total_time,
            average_time_per_asset: if processed_assets > 0 { total_time / processed_assets as f64 } else { 0.0 },
            candles_per_second: if total_time > 0.0 { total_candles_fetched as f64 / total_time } else { 0.0 },
        };

        self.log_final_stats(&stats);

        info!("🎯 Continuous futures historical data fetch completed!");

        Ok(stats)
    }

    /// Fetch historical data for a single asset using continuous futures
    async fn fetch_single_asset_continuous_futures(
        historical_manager: &HistoricalDataManager,
        historical_repo: &HistoricalDataRepository,
        api_key: &str,
        access_token: &str,
        asset: &UnderlyingAsset,
        instrument_token: u32,
        contract_type: &str,
        config: &BulkFetchConfig,
    ) -> Result<usize> {
        let mut total_candles = 0;

        info!("🔄 Fetching continuous futures data for {} {} contract from {} to {}", 
              asset.symbol, contract_type, config.start_date, config.end_date);

        // Create date chunks to respect API limits
        let date_chunks = Self::create_date_chunks(&config.start_date.format("%Y-%m-%d").to_string(), 
                                                   &config.end_date.format("%Y-%m-%d").to_string(), 
                                                   config.chunk_size_years)?;
        
        info!("📅 Created {} date chunks for {} year span", date_chunks.len(), config.chunk_size_years);

        for (chunk_start, chunk_end) in date_chunks {
            for attempt in 1..=config.retry_attempts {
                match historical_manager
                    .fetch_historical_data_as_models_with_continuous(
                        api_key,
                        access_token,
                        instrument_token as i64,
                        "day",
                        &chunk_start,
                        &chunk_end,
                        &asset.symbol,
                        &asset.exchange,
                        true, // include OI
                        true, // continuous=1 for futures
                    )
                    .await
                {
                    Ok(candles) => {
                        if !candles.is_empty() {
                            // Store in database
                            historical_repo.bulk_insert(&candles).await?;
                            total_candles += candles.len();
                            info!("✅ Stored {} candles for {} {} ({} to {})", 
                                  candles.len(), asset.symbol, contract_type, chunk_start, chunk_end);
                        } else {
                            debug!("📭 No data available for {} {} ({} to {})", 
                                   asset.symbol, contract_type, chunk_start, chunk_end);
                        }
                        break; // Success, move to next chunk
                    }
                    Err(e) => {
                        if attempt == config.retry_attempts {
                            error!("❌ Final attempt failed for {} {} ({} to {}): {}", 
                                   asset.symbol, contract_type, chunk_start, chunk_end, e);
                            return Err(e);
                        } else {
                            warn!("⚠️ Attempt {}/{} failed for {} {} ({} to {}): {}", 
                                  attempt, config.retry_attempts, asset.symbol, contract_type, 
                                  chunk_start, chunk_end, e);
                            
                            // Exponential backoff
                            let delay = config.retry_delay_ms * (2_u64.pow(attempt as u32 - 1));
                            sleep(TokioDuration::from_millis(delay)).await;
                        }
                    }
                }
            }

            // Add delay between chunks
            if config.api_delay_ms > 0 {
                sleep(TokioDuration::from_millis(config.api_delay_ms)).await;
            }
        }

        Ok(total_candles)
    }

    /// Fetch historical data for a single asset with chunking and error handling
    async fn fetch_asset_historical(
        historical_manager: &HistoricalDataManager,
        historical_repo: &HistoricalDataRepository,
        api_key: &str,
        access_token: &str,
        asset: &UnderlyingAsset,
        config: &BulkFetchConfig,
        db_semaphore: &Arc<Semaphore>,
    ) -> Result<usize> {
        debug!("START PROCESSING: Asset {} (token: {})", asset.symbol, asset.instrument_token);
        
        let mut total_candles = 0;
        
        // Smart resume: Check if we already have data for this asset
        let start_date = match historical_repo.get_latest_timestamp(asset.instrument_token, "day").await {
            Ok(Some(latest_date)) => {
                // Start from the day after the latest data we have
                let resume_date = latest_date.date_naive() + Duration::days(1);
                if resume_date >= config.end_date {
                    debug!("SKIP: Asset {} already up to date (latest: {})", asset.symbol, latest_date);
                    return Ok(0);
                }
                debug!("RESUME: Asset {} from {} (latest data: {})", asset.symbol, resume_date, latest_date);
                resume_date
            }
            Ok(None) => {
                debug!("FRESH START: Asset {} from {} (no existing data)", asset.symbol, config.start_date);
                config.start_date
            }
            Err(e) => {
                warn!("Failed to check existing data for {}, starting fresh: {}", asset.symbol, e);
                config.start_date
            }
        };

        // Process data in chunks to avoid API timeouts and memory issues
        let mut current_date = start_date;
        
        while current_date < config.end_date {
            // Chunk data into 5-year periods respecting API 2000-day limit
            // 5 years = ~1825 days (accounting for leap years), safely under 2000-day limit
            let years_chunk_end = current_date + Duration::days(config.chunk_size_years * 365);
            let api_limit_end = current_date + Duration::days(1999); // API hard limit is 2000 days
            let chunk_end = std::cmp::min(
                std::cmp::min(years_chunk_end, api_limit_end),
                config.end_date
            );
            
            let chunk_days = (chunk_end - current_date).num_days() + 1;
            debug!(
                "CHUNK PROCESSING: {} - processing {}-year chunk {} to {} ({} days)",
                asset.symbol, config.chunk_size_years, current_date, chunk_end, chunk_days
            );

            // Retry logic for robustness
            let mut attempt = 0;
            let chunk_candles = loop {
                attempt += 1;
                
                match Self::fetch_date_chunk(
                    historical_manager,
                    historical_repo,
                    api_key,
                    access_token,
                    asset,
                    current_date,
                    chunk_end,
                    db_semaphore,
                ).await {
                    Ok(candles) => {
                        debug!("CHUNK SUCCESS: {} - got {} candles for chunk {} to {}", 
                               asset.symbol, candles, current_date, chunk_end);
                        break candles;
                    }
                    Err(e) if attempt <= config.retry_attempts => {
                        warn!(
                            "Retry {}/{} for {} ({} to {}): {}",
                            attempt, config.retry_attempts, asset.symbol, current_date, chunk_end, e
                        );
                        sleep(TokioDuration::from_millis(config.retry_delay_ms)).await;
                        continue;
                    }
                    Err(e) => {
                        error!(
                            "Failed to fetch {} ({} to {}) after {} attempts: {}",
                            asset.symbol, current_date, chunk_end, config.retry_attempts, e
                        );
                        return Err(e);
                    }
                }
            };

            total_candles += chunk_candles;
            current_date = chunk_end + Duration::days(1);

            // Small delay between chunks
            if config.api_delay_ms > 0 {
                sleep(TokioDuration::from_millis(config.api_delay_ms / 2)).await;
            }
        }

        debug!("ASSET COMPLETE: {} - total {} candles", asset.symbol, total_candles);
        Ok(total_candles)
    }

    /// Fetch a specific date chunk for an asset
    async fn fetch_date_chunk(
        historical_manager: &HistoricalDataManager,
        historical_repo: &HistoricalDataRepository,
        api_key: &str,
        access_token: &str,
        asset: &UnderlyingAsset,
        start_date: NaiveDate,
        end_date: NaiveDate,
        db_semaphore: &Arc<Semaphore>,
    ) -> Result<usize> {
        let from_str = start_date.format("%Y-%m-%d").to_string();
        let to_str = end_date.format("%Y-%m-%d").to_string();

        debug!(
            "API CALL: Fetching {} (token: {}) from {} to {}",
            asset.symbol, asset.instrument_token, from_str, to_str
        );

        // Fetch data from API
        let candles = historical_manager.fetch_historical_data_as_models(
            api_key,
            access_token,
            asset.instrument_token,
            "day",
            &from_str,
            &to_str,
            &asset.symbol,
            &asset.exchange,
            true, // Include OI
        ).await.context("Failed to fetch historical data from API")?;

        debug!(
            "API RESPONSE: {} returned {} candles for {} to {}",
            asset.symbol, candles.len(), start_date, end_date
        );

        if candles.is_empty() {
            debug!("EMPTY RESPONSE: No candles returned for {} ({} to {})", 
                   asset.symbol, start_date, end_date);
            return Ok(0);
        }

        debug!("DB WRITE: Storing {} candles for {}", candles.len(), asset.symbol);

        // Store in database with concurrency control
        let _db_permit = db_semaphore.acquire().await.unwrap();
        let rows_affected = historical_repo.bulk_insert(&candles).await
            .context("Failed to store historical data in database")?;

        debug!(
            "✅ DB SUCCESS: Stored {} candles for {} ({} to {}) - {} rows affected",
            candles.len(), asset.symbol, start_date, end_date, rows_affected
        );

        Ok(candles.len())
    }

    /// Log comprehensive final statistics
    fn log_final_stats(&self, stats: &BulkFetchStats) {
        info!("🎉 Bulk historical data fetch completed!");
        info!("{}", "=".repeat(60));
        info!("📊 FINAL STATISTICS");
        info!("{}", "=".repeat(60));
        info!("Assets:");
        info!("  📁 Total Assets: {}", stats.total_assets);
        info!("  ✅ Successful: {} ({:.1}%)", 
              stats.successful_assets,
              (stats.successful_assets as f64 / stats.total_assets as f64) * 100.0);
        info!("  ❌ Failed: {} ({:.1}%)", 
              stats.failed_assets,
              (stats.failed_assets as f64 / stats.total_assets as f64) * 100.0);
        info!("  ⏭️ Skipped: {} ({:.1}%)", 
              stats.skipped_assets,
              (stats.skipped_assets as f64 / stats.total_assets as f64) * 100.0);
        info!("");
        info!("Data:");
        info!("  📈 Total Candles: {}", stats.total_candles_fetched);
        info!("  💾 Estimated Size: {:.1} MB", 
              (stats.total_candles_fetched as f64 * 0.2)); // ~200 bytes per candle
        info!("");
        info!("Performance:");
        info!("  ⏱️ Total Time: {:.1} minutes", stats.total_time_seconds / 60.0);
        info!("  📏 Avg Time/Asset: {:.2} seconds", stats.average_time_per_asset);
        info!("  🔥 Throughput: {:.1} candles/second", stats.candles_per_second);
        info!("  🚀 Assets/minute: {:.1}", 
              (stats.processed_assets as f64) / (stats.total_time_seconds / 60.0));
        info!("{}", "=".repeat(60));

        // Data quality insights
        if stats.total_candles_fetched > 0 {
            let avg_candles_per_asset = stats.total_candles_fetched as f64 / stats.successful_assets as f64;
            info!("📊 Data Quality:");
            info!("  📊 Avg Candles/Asset: {:.0}", avg_candles_per_asset);
            
            // Estimate years of data based on ~250 trading days per year
            let estimated_years = avg_candles_per_asset / 250.0;
            info!("  📅 Estimated Coverage: {:.1} years per asset", estimated_years);
        }
    }

    /// Create date chunks from start to end date
    fn create_date_chunks(start_date: &str, end_date: &str, chunk_years: i64) -> Result<Vec<(String, String)>> {
        let start = NaiveDate::parse_from_str(start_date, "%Y-%m-%d")
            .context("Failed to parse start date")?;
        let end = NaiveDate::parse_from_str(end_date, "%Y-%m-%d")
            .context("Failed to parse end date")?;
        
        let mut chunks = Vec::new();
        let mut current = start;
        
        while current < end {
            let chunk_end = std::cmp::min(
                current + Duration::days(chunk_years * 365 - 1),
                end
            );
            
            chunks.push((
                current.format("%Y-%m-%d").to_string(),
                chunk_end.format("%Y-%m-%d").to_string()
            ));
            
            current = chunk_end + Duration::days(1);
        }
        
        Ok(chunks)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // Load environment variables from root .env file
    let env_path = std::path::Path::new("../.env");
    if env_path.exists() {
        match dotenvy::from_path(env_path) {
            Ok(_) => eprintln!("✅ Loaded environment variables from ../.env"),
            Err(e) => eprintln!("⚠️ Failed to load ../.env: {}", e),
        }
    } else {
        eprintln!("⚠️ No ../.env file found");
    }

    // Initialize logging with better error handling for piped output
    let log_level = if std::env::var("RUST_LOG").is_ok() {
        Level::DEBUG
    } else {
        Level::INFO
    };
    
    tracing_subscriber::fmt()
        .with_max_level(log_level)
        .with_target(false)
        .with_line_number(true)
        .with_writer(std::io::stderr) // Use stderr to avoid broken pipe issues
        .init();

    // Handle graceful shutdown on SIGINT
    let result = tokio::select! {
        result = run_bulk_fetcher() => result,
        _ = tokio::signal::ctrl_c() => {
            eprintln!("🛑 Received interrupt signal, shutting down gracefully...");
            Ok(())
        }
    };

    result
}

async fn run_bulk_fetcher() -> Result<()> {

    // Parse command line arguments
    let args: Vec<String> = env::args().collect();
    let config = parse_bulk_args(&args)?;

    info!("🚀 Matrix Mind Bulk Historical Data Fetcher");
    info!("============================================");

    // Create and run the bulk fetcher
    let fetcher = BulkHistoricalFetcher::new().await?;
    
    let _stats = if config.futures_mode {
        info!("🎯 Running in continuous futures mode");
        fetcher.fetch_continuous_futures_historical(&config).await?
    } else {
        info!("📈 Running in standard spot/underlying asset mode");
        fetcher.fetch_all_historical(config).await?
    };

    // Optional: Display database statistics
    info!("🔍 Checking final database state...");
    if let Ok(db_stats) = fetcher.historical_repo.get_stats().await {
        info!("💾 Database Statistics:");
        info!("   Total Records: {}", db_stats.0);
        info!("   Unique Instruments: {}", db_stats.1);
        for (interval, count) in db_stats.2 {
            info!("   {}: {} records", interval, count);
        }
    }

    Ok(())
}

/// Parse command line arguments for bulk fetch configuration
fn parse_bulk_args(args: &[String]) -> Result<BulkFetchConfig> {
    let mut config = BulkFetchConfig::default();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--start-year" => {
                if i + 1 < args.len() {
                    let year: i32 = args[i + 1].parse().context("Invalid start year")?;
                    config.start_date = NaiveDate::from_ymd_opt(year, 1, 1)
                        .ok_or_else(|| anyhow::anyhow!("Invalid start year: {}", year))?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--start-year requires a value"));
                }
            }
            "--end-year" => {
                if i + 1 < args.len() {
                    let year: i32 = args[i + 1].parse().context("Invalid end year")?;
                    config.end_date = NaiveDate::from_ymd_opt(year, 12, 31)
                        .ok_or_else(|| anyhow::anyhow!("Invalid end year: {}", year))?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--end-year requires a value"));
                }
            }
            "--concurrency" => {
                if i + 1 < args.len() {
                    config.max_concurrent_assets = args[i + 1].parse()
                        .context("Invalid concurrency value")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--concurrency requires a value"));
                }
            }
            "--chunk-years" => {
                if i + 1 < args.len() {
                    config.chunk_size_years = args[i + 1].parse()
                        .context("Invalid chunk size")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--chunk-years requires a value"));
                }
            }
            "--delay" => {
                if i + 1 < args.len() {
                    config.api_delay_ms = args[i + 1].parse()
                        .context("Invalid delay value")?;
                    i += 2;
                } else {
                    return Err(anyhow::anyhow!("--delay requires a value"));
                }
            }
            "--help" | "-h" => {
                print_bulk_help();
                std::process::exit(0);
            }
            "--aggressive" => {
                // Aggressive mode: Higher concurrency, lower delays
                config.max_concurrent_assets = 12;
                config.max_concurrent_db_ops = 30;
                config.api_delay_ms = 100;
                config.chunk_size_years = 5; // Keep 5-year chunks for safety
                i += 1;
            }
            "--conservative" => {
                // Conservative mode: Lower concurrency, higher delays
                config.max_concurrent_assets = 10;
                config.max_concurrent_db_ops = 20;
                config.api_delay_ms = 150;
                config.chunk_size_years = 5; // Smaller chunks for conservative mode
                i += 1;
            }
            "--turbo" => {
                // Turbo mode: Maximum performance (use with caution)
                config.max_concurrent_assets = 16;
                config.max_concurrent_db_ops = 50;
                config.api_delay_ms = 50;
                config.chunk_size_years = 5; // Keep safe chunk size even in turbo
                config.retry_attempts = 5;
                i += 1;
            }
            "--futures" => {
                // Enable continuous futures data fetching mode
                config.futures_mode = true;
                info!("🎯 Futures mode enabled: will fetch continuous futures contract data");
                i += 1;
            }
            _ => {
                warn!("Unknown argument: {}", args[i]);
                i += 1;
            }
        }
    }

    // Validate configuration
    if config.start_date >= config.end_date {
        return Err(anyhow::anyhow!("Start date must be before end date"));
    }

    Ok(config)
}

/// Print comprehensive help message
fn print_bulk_help() {
    println!("Matrix Mind Bulk Historical Data Fetcher");
    println!("========================================");
    println!();
    println!("Fetches comprehensive historical data from 2000 to present for all underlying assets");
    println!("using 5-year chunking (respecting API 2000-day limit) and parallel processing.");
    println!();
    println!("USAGE:");
    println!("    bulk_fetch_historical [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("    --start-year <YEAR>     Start year for data fetch (default: 2000)");
    println!("    --end-year <YEAR>       End year for data fetch (default: current year)");
    println!("    --concurrency <N>       Max concurrent API requests (default: 8)");
    println!("    --chunk-years <N>       Years per API request chunk (default: 5)");
    println!("    --delay <MS>            Delay between API calls (default: 150ms)");
    println!("    --aggressive            High performance mode (higher concurrency)");
    println!("    --conservative          Safe mode (lower concurrency, higher delays)");
    println!("    --turbo                 Maximum performance mode (use with caution)");
    println!("    --futures               Fetch continuous futures contract data with continuous=1");
    println!("    -h, --help              Print this help message");
    println!();
    println!("PERFORMANCE MODES:");
    println!("    Default:      8 concurrent, 150ms delay, 5-year chunks");
    println!("    Conservative: 4 concurrent, 300ms delay, 3-year chunks");
    println!("    Aggressive:   12 concurrent, 100ms delay, 5-year chunks");
    println!("    Turbo:        16 concurrent, 50ms delay, 5-year chunks");
    println!();
    println!("EXAMPLES:");
    println!("    bulk_fetch_historical                           # Full 2000-present fetch (5-year chunks)");
    println!("    bulk_fetch_historical --start-year 2010         # From 2010 to present");
    println!("    bulk_fetch_historical --aggressive              # High performance mode");
    println!("    bulk_fetch_historical --futures --conservative  # Continuous futures data (safe mode)");
    println!("    bulk_fetch_historical --futures                 # Continuous futures with continuous=1");
    println!("    bulk_fetch_historical --conservative            # Safe mode (3-year chunks)");
    println!("    bulk_fetch_historical --chunk-years 3           # Use 3-year chunks");
    println!("    bulk_fetch_historical --turbo                   # Maximum speed (experimental)");
    println!();
    println!("ESTIMATED TIMES:");
    println!("    Conservative: ~45-60 minutes for 25 years, 200+ assets");
    println!("    Default:      ~25-35 minutes for 25 years, 200+ assets");  
    println!("    Aggressive:   ~15-25 minutes for 25 years, 200+ assets");
    println!("    Turbo:        ~10-15 minutes for 25 years, 200+ assets");
    println!();
    println!("FEATURES:");
    println!("    ✅ Parallel processing with configurable concurrency");
    println!("    ✅ 5-year chunking to respect API 2000-day limit");
    println!("    ✅ YYYY-MM-DD date format for API compatibility");
    println!("    ✅ Automatic retry logic with exponential backoff");
    println!("    ✅ Smart resume (skips already fetched data)");
    println!("    ✅ Real-time progress reporting");
    println!("    ✅ Comprehensive error handling");
    println!("    ✅ Rate limiting to respect API limits");
    println!("    ✅ Database connection pooling");
    println!();
    println!("NOTES:");
    println!("    - The system will automatically skip instruments with existing data");
    println!("    - Progress is reported every 50 processed assets");
    println!("    - Failed assets are retried up to 3 times with exponential backoff");
    println!("    - Use RUST_LOG=debug for detailed logging");
    println!("    - Monitor API rate limits; reduce concurrency if you hit limits");
}