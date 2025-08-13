use anyhow::Result;
use chrono::{DateTime, Utc, NaiveDate, TimeZone, Duration, Datelike, Timelike};
use std::collections::HashMap;
use tokio::time::{sleep, Duration as TokioDuration};
use tracing::{info, warn, error, debug};

use crate::kite::instruments::{InstrumentManager, Instrument};
use crate::kite::historical::{HistoricalDataManager, ContractTracker, FuturesContract, OHLCVCandle};

/// Daily data synchronization and update manager
pub struct DataSyncManager {
    instrument_manager: InstrumentManager,
    historical_manager: HistoricalDataManager,
    contract_tracker: ContractTracker,
    api_key: String,
    access_token: String,
    last_sync: Option<DateTime<Utc>>,
}

/// Configuration for data synchronization
#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub sync_time_ist: (u8, u8), // Hour, Minute in IST (e.g., (8, 30) for 8:30 AM)
    pub historical_days_back: u32, // How many days of historical data to maintain
    pub intervals: Vec<String>,    // Which intervals to sync ["1minute", "5minute", "day"]
    pub enable_oi: bool,          // Include Open Interest data
    pub rate_limit_delay_ms: u64, // Delay between API calls in milliseconds
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            sync_time_ist: (8, 30), // 8:30 AM IST (before market opens at 9:15 AM)
            historical_days_back: 365, // 1 year of data
            intervals: vec![
                "minute".to_string(),
                "5minute".to_string(), 
                "15minute".to_string(),
                "day".to_string()
            ],
            enable_oi: true,
            rate_limit_delay_ms: 200, // 200ms between calls = max 5 calls/second
        }
    }
}

/// Sync operation result
#[derive(Debug)]
pub struct SyncResult {
    pub success: bool,
    pub instruments_updated: usize,
    pub contracts_processed: usize,
    pub historical_candles_fetched: usize,
    pub errors: Vec<String>,
    pub sync_duration_seconds: u64,
}

impl DataSyncManager {
    pub fn new(api_key: String, access_token: String) -> Self {
        Self {
            instrument_manager: InstrumentManager::new(),
            historical_manager: HistoricalDataManager::new(),
            contract_tracker: ContractTracker::new(),
            api_key,
            access_token,
            last_sync: None,
        }
    }

    /// Perform full daily synchronization
    pub async fn perform_daily_sync(&mut self, config: &SyncConfig) -> Result<SyncResult> {
        let sync_start = Utc::now();
        info!("🔄 Starting daily data synchronization...");

        let mut result = SyncResult {
            success: false,
            instruments_updated: 0,
            contracts_processed: 0,
            historical_candles_fetched: 0,
            errors: Vec::new(),
            sync_duration_seconds: 0,
        };

        // Step 1: Fetch latest instruments
        match self.fetch_instruments().await {
            Ok(instruments) => {
                result.instruments_updated = instruments.len();
                info!("✅ Fetched {} instruments", instruments.len());

                // Step 2: Process and classify futures contracts
                let fo_instruments = self.instrument_manager.filter_fo_instruments(&instruments);
                self.contract_tracker.process_contracts(&instruments);
                result.contracts_processed = fo_instruments.len();
                info!("✅ Processed {} futures contracts", fo_instruments.len());

                // Step 3: Sync historical data for active contracts
                if let Err(e) = self.sync_historical_data(&fo_instruments, config, &mut result).await {
                    result.errors.push(format!("Historical data sync failed: {}", e));
                }

                // Step 4: Check for contract rollovers
                self.check_contract_rollovers(&mut result);

                result.success = result.errors.is_empty();
            }
            Err(e) => {
                let error_msg = format!("Failed to fetch instruments: {}", e);
                error!("{}", error_msg);
                result.errors.push(error_msg);
            }
        }

        result.sync_duration_seconds = (Utc::now() - sync_start).num_seconds() as u64;
        self.last_sync = Some(Utc::now());

        if result.success {
            info!("✅ Daily sync completed successfully in {}s", result.sync_duration_seconds);
        } else {
            warn!("⚠️ Daily sync completed with {} errors", result.errors.len());
        }

        Ok(result)
    }

    /// Fetch instruments data
    async fn fetch_instruments(&self) -> Result<Vec<Instrument>> {
        self.instrument_manager
            .fetch_instruments(&self.api_key, &self.access_token)
            .await
    }

    /// Sync historical data for futures contracts
    async fn sync_historical_data(
        &self,
        fo_instruments: &[&Instrument],
        config: &SyncConfig,
        result: &mut SyncResult,
    ) -> Result<()> {
        info!("📈 Syncing historical data for {} contracts...", fo_instruments.len());

        // Calculate date range
        let end_date = Utc::now().naive_utc().date();
        let start_date = end_date - Duration::days(config.historical_days_back as i64);
        let from_str = start_date.format("%Y-%m-%d").to_string();
        let to_str = end_date.format("%Y-%m-%d").to_string();

        let mut total_candles = 0;

        // Process in batches to avoid overwhelming the API
        const BATCH_SIZE: usize = 10;
        
        for (batch_idx, batch) in fo_instruments.chunks(BATCH_SIZE).enumerate() {
            info!("Processing batch {} of {}", batch_idx + 1, (fo_instruments.len() + BATCH_SIZE - 1) / BATCH_SIZE);
            
            for instrument in batch {
                // Process each interval for this instrument
                for interval in &config.intervals {
                    match self.historical_manager.fetch_historical_data(
                        &self.api_key,
                        &self.access_token,
                        instrument.instrument_token,
                        interval,
                        &from_str,
                        &to_str,
                        config.enable_oi,
                    ).await {
                        Ok(candles) => {
                            total_candles += candles.len();
                            debug!(
                                "✅ Fetched {} {} candles for {} ({})",
                                candles.len(),
                                interval,
                                instrument.tradingsymbol,
                                instrument.instrument_token
                            );
                            
                            // Here you would store candles to database
                            // For now, we just count them
                        }
                        Err(e) => {
                            let error_msg = format!(
                                "Failed to fetch {} data for {}: {}",
                                interval, instrument.tradingsymbol, e
                            );
                            warn!("{}", error_msg);
                            result.errors.push(error_msg);
                        }
                    }

                    // Rate limiting
                    sleep(TokioDuration::from_millis(config.rate_limit_delay_ms)).await;
                }
            }

            // Longer pause between batches
            sleep(TokioDuration::from_secs(2)).await;
        }

        result.historical_candles_fetched = total_candles;
        info!("📊 Total historical candles fetched: {}", total_candles);

        Ok(())
    }

    /// Check for upcoming contract rollovers
    fn check_contract_rollovers(&self, result: &mut SyncResult) {
        let expiring_contracts = self.contract_tracker.get_expiring_contracts(7); // Within 7 days
        
        if !expiring_contracts.is_empty() {
            warn!("⚠️ {} contracts expiring within 7 days:", expiring_contracts.len());
            
            for contract in &expiring_contracts {
                warn!(
                    "   {} ({}) expires on {}",
                    contract.trading_symbol,
                    contract.underlying_symbol,
                    contract.expiry_date
                );
            }

            result.errors.push(format!(
                "{} contracts expiring soon - review rollover strategy",
                expiring_contracts.len()
            ));
        }
    }

    /// Get next optimal sync time based on IST schedule
    pub fn get_next_sync_time(&self, config: &SyncConfig) -> DateTime<Utc> {
        let now_utc = Utc::now();
        
        // Convert UTC to IST (UTC+5:30)
        let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
        let now_ist = now_utc.with_timezone(&ist_offset);
        
        // Target sync time in IST
        let target_time_ist = ist_offset.from_local_datetime(&now_ist.date_naive().and_hms_opt(config.sync_time_ist.0 as u32, config.sync_time_ist.1 as u32, 0).unwrap())
            .unwrap();
        
        // If target time has passed today, schedule for tomorrow
        let next_sync_ist = if now_ist >= target_time_ist {
            target_time_ist + Duration::days(1)
        } else {
            target_time_ist
        };
        
        // Convert back to UTC
        next_sync_ist.with_timezone(&Utc)
    }

    /// Check if it's time for scheduled sync
    pub fn should_sync_now(&self, _config: &SyncConfig) -> bool {
        if let Some(last_sync) = self.last_sync {
            let hours_since_last = (Utc::now() - last_sync).num_hours();
            hours_since_last >= 24 // At least 24 hours since last sync
        } else {
            true // First sync
        }
    }

    /// Get contract statistics
    pub fn get_contract_stats(&self) -> HashMap<String, usize> {
        self.contract_tracker.get_statistics()
    }

    /// Get current month contracts (most liquid)
    pub fn get_current_month_contracts(&self) -> Vec<&FuturesContract> {
        self.contract_tracker.get_current_month_contracts()
    }

    /// Get rollover schedule for all underlyings
    pub fn get_rollover_schedule(&self) -> HashMap<String, Vec<(crate::kite::historical::ContractType, NaiveDate)>> {
        self.contract_tracker.get_rollover_schedule()
    }

    /// Fetch recent historical data for a specific contract
    pub async fn fetch_recent_data_for_contract(
        &self,
        instrument_token: u32,
        interval: &str,
        days_back: u32,
    ) -> Result<Vec<OHLCVCandle>> {
        self.historical_manager.fetch_recent_data(
            &self.api_key,
            &self.access_token,
            instrument_token,
            interval,
            days_back,
        ).await
    }

    /// Check if market is open (basic IST time check)
    pub fn is_market_hours() -> bool {
        let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
        let now_ist = Utc::now().with_timezone(&ist_offset);
        
        let hour = now_ist.hour();
        let minute = now_ist.minute();
        let weekday = now_ist.weekday();
        
        // Market hours: Monday-Friday, 9:15 AM to 3:30 PM IST
        match weekday {
            chrono::Weekday::Sat | chrono::Weekday::Sun => false,
            _ => {
                let current_minutes = hour * 60 + minute;
                let market_open = 9 * 60 + 15;  // 9:15 AM
                let market_close = 15 * 60 + 30; // 3:30 PM
                
                current_minutes >= market_open && current_minutes <= market_close
            }
        }
    }

    /// Get last sync information
    pub fn get_last_sync(&self) -> Option<DateTime<Utc>> {
        self.last_sync
    }
}
