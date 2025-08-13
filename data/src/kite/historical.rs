use anyhow::{Result, Context};
use chrono::{DateTime, Utc, NaiveDate, Duration};
use rust_decimal::prelude::FromPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{info, warn, error, debug};
use crate::database::models::{CreateHistoricalData, HistoricalDataRepository, UnderlyingAsset};

/// Kite Connect historical data response structure
#[derive(Debug, Deserialize)]
pub struct KiteHistoricalResponse {
    pub status: String,
    pub data: KiteHistoricalData,
}

#[derive(Debug, Deserialize)]
pub struct KiteHistoricalData {
    pub candles: Vec<serde_json::Value>, // Raw candle data array
}

/// Historical data candle structure (legacy - keeping for compatibility)
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OHLCVCandle {
    pub instrument_token: u32,
    pub timestamp: DateTime<Utc>,
    pub interval: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub oi: Option<u64>, // Open Interest (for F&O)
}

/// Contract type classification
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum ContractType {
    Current,    // Current month
    Next,       // Next month
    Far,        // Far month (3rd month)
}

/// Futures contract with tracking information
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FuturesContract {
    pub instrument_token: u32,
    pub exchange_token: u32,
    pub trading_symbol: String,
    pub underlying_symbol: String,
    pub name: String,
    pub expiry_date: NaiveDate,
    pub contract_type: ContractType,
    pub lot_size: u32,
    pub tick_size: f64,
    pub is_active: bool,
    pub segment: String, // NFO-FUT or BFO-FUT
    pub exchange: String,
}

/// Historical data fetcher and manager
#[derive(Clone)]
pub struct HistoricalDataManager {
    client: reqwest::Client,
    base_url: String,
}

impl HistoricalDataManager {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60)) // Longer timeout for historical data
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            base_url: "https://api.kite.trade".to_string(),
        }
    }

    /// Fetch historical data for a specific instrument
    pub async fn fetch_historical_data(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: u32,
        interval: &str,
        from_date: &str,
        to_date: &str,
        include_oi: bool,
    ) -> Result<Vec<OHLCVCandle>> {
        self.fetch_historical_data_with_continuous(
            api_key,
            access_token,
            instrument_token,
            interval,
            from_date,
            to_date,
            include_oi,
            false, // continuous = false for backward compatibility
        ).await
    }

    /// Fetch historical data with optional continuous parameter for futures contracts
    pub async fn fetch_historical_data_with_continuous(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: u32,
        interval: &str,
        from_date: &str,
        to_date: &str,
        include_oi: bool,
        continuous: bool,
    ) -> Result<Vec<OHLCVCandle>> {
        let url = format!(
            "{}/instruments/historical/{}/{}",
            self.base_url, instrument_token, interval
        );

        info!(
            "📈 Fetching historical data for token {} ({} to {}, interval: {}, continuous: {})",
            instrument_token, from_date, to_date, interval, continuous
        );

        let mut query_params = vec![
            ("from", from_date),
            ("to", to_date),
        ];

        if include_oi {
            query_params.push(("oi", "1"));
        }

        if continuous {
            query_params.push(("continuous", "1"));
        }

        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", api_key, access_token))
            .query(&query_params)
            .send()
            .await?;

        if response.status().is_success() {
            let json_data: serde_json::Value = response.json().await?;
            
            if json_data["status"] == "success" {
                let candles_data = &json_data["data"]["candles"];
                let mut candles = Vec::new();

                if let Some(candles_array) = candles_data.as_array() {
                    for candle_data in candles_array {
                        if let Some(candle_array) = candle_data.as_array() {
                            // Kite returns: [timestamp, open, high, low, close, volume, oi]
                            if candle_array.len() >= 6 {
                                let timestamp_str = candle_array[0].as_str().unwrap_or("");
                                let timestamp = DateTime::parse_from_str(timestamp_str, "%Y-%m-%dT%H:%M:%S%z")?
                                    .with_timezone(&Utc);

                                let candle = OHLCVCandle {
                                    instrument_token,
                                    timestamp,
                                    interval: interval.to_string(),
                                    open: candle_array[1].as_f64().unwrap_or(0.0),
                                    high: candle_array[2].as_f64().unwrap_or(0.0),
                                    low: candle_array[3].as_f64().unwrap_or(0.0),
                                    close: candle_array[4].as_f64().unwrap_or(0.0),
                                    volume: candle_array[5].as_u64().unwrap_or(0),
                                    oi: if candle_array.len() > 6 { 
                                        candle_array[6].as_u64() 
                                    } else { 
                                        None 
                                    },
                                };
                                candles.push(candle);
                            }
                        }
                    }
                }

                info!("✅ Fetched {} candles for instrument {}", candles.len(), instrument_token);
                Ok(candles)
            } else {
                let error_msg = json_data["message"].as_str().unwrap_or("Unknown error");
                Err(anyhow::anyhow!("API Error: {}", error_msg))
            }
        } else {
            Err(anyhow::anyhow!("HTTP error: {}", response.status()))
        }
    }

    /// Fetch multiple intervals of historical data
    pub async fn fetch_multi_interval_data(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: u32,
        intervals: &[&str],
        from_date: &str,
        to_date: &str,
    ) -> Result<HashMap<String, Vec<OHLCVCandle>>> {
        let mut results = HashMap::new();

        for &interval in intervals {
            // Add delay between requests to respect rate limits
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

            match self.fetch_historical_data(
                api_key,
                access_token,
                instrument_token,
                interval,
                from_date,
                to_date,
                true, // Include OI for futures
            ).await {
                Ok(candles) => {
                    results.insert(interval.to_string(), candles);
                }
                Err(e) => {
                    warn!("Failed to fetch {} interval data for {}: {}", interval, instrument_token, e);
                }
            }
        }

        Ok(results)
    }

    /// Get the most recent N days of data
    pub async fn fetch_recent_data(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: u32,
        interval: &str,
        days_back: u32,
    ) -> Result<Vec<OHLCVCandle>> {
        let end_date = Utc::now().naive_utc().date();
        let start_date = end_date - chrono::Duration::days(days_back as i64);

        let from_str = start_date.format("%Y-%m-%d").to_string();
        let to_str = end_date.format("%Y-%m-%d").to_string();

        self.fetch_historical_data(
            api_key,
            access_token,
            instrument_token,
            interval,
            &from_str,
            &to_str,
            true,
        ).await
    }

    /// Fetch daily data for all underlying assets and store in database
    pub async fn fetch_daily_data_for_all_assets(
        &self,
        api_key: &str,
        access_token: &str,
        assets: &[UnderlyingAsset],
        days_back: u32,
        historical_repo: &HistoricalDataRepository,
        batch_size: usize,
        delay_ms: u64,
    ) -> Result<FetchSummary> {
        info!("🚀 Starting daily data fetch for {} underlying assets", assets.len());
        
        let mut summary = FetchSummary::new();
        let end_date = Utc::now();
        let start_date = end_date - Duration::days(days_back as i64);
        
        let from_str = start_date.format("%Y-%m-%d 00:00:00").to_string();
        let to_str = end_date.format("%Y-%m-%d 23:59:59").to_string();

        for chunk in assets.chunks(batch_size) {
            info!("Processing batch of {} assets", chunk.len());
            
            for asset in chunk {
                debug!("Fetching daily data for {} (token: {})", asset.symbol, asset.instrument_token);
                
                // Check if we already have recent data
                match historical_repo.get_latest_timestamp(asset.instrument_token, "day").await {
                    Ok(Some(latest)) => {
                        let days_since = (Utc::now() - latest).num_days();
                        if days_since <= 1 {
                            debug!("Skipping {} - data is up to date (last: {})", asset.symbol, latest);
                            summary.skipped += 1;
                            continue;
                        }
                        debug!("Updating {} - last data from {} days ago", asset.symbol, days_since);
                    }
                    Ok(None) => {
                        debug!("No existing data for {}, fetching full history", asset.symbol);
                    }
                    Err(e) => {
                        warn!("Failed to check existing data for {}: {}", asset.symbol, e);
                    }
                }

                // Fetch historical data from API
                match self.fetch_historical_data_as_models(
                    api_key,
                    access_token,
                    asset.instrument_token,
                    "day",
                    &from_str,
                    &to_str,
                    &asset.symbol,
                    &asset.exchange,
                    true, // Include OI
                ).await {
                    Ok(candles) => {
                        if candles.is_empty() {
                            warn!("No data returned for {}", asset.symbol);
                            summary.no_data += 1;
                            continue;
                        }

                        // Store in database
                        match historical_repo.bulk_insert(&candles).await {
                            Ok(rows_affected) => {
                                info!("✅ Stored {} candles for {} (rows affected: {})", 
                                     candles.len(), asset.symbol, rows_affected);
                                summary.success += 1;
                                summary.total_candles += candles.len();
                            }
                            Err(e) => {
                                error!("Failed to store data for {}: {}", asset.symbol, e);
                                summary.failed += 1;
                            }
                        }
                    }
                    Err(e) => {
                        error!("Failed to fetch data for {} ({}): {}", asset.symbol, asset.instrument_token, e);
                        summary.failed += 1;
                    }
                }

                // Rate limiting delay
                if delay_ms > 0 {
                    tokio::time::sleep(tokio::time::Duration::from_millis(delay_ms)).await;
                }
            }

            // Longer delay between batches
            if delay_ms > 0 {
                tokio::time::sleep(tokio::time::Duration::from_millis(delay_ms * 3)).await;
            }
        }

        summary.log_summary();
        Ok(summary)
    }

    /// Fetch historical data and convert to database models
    pub async fn fetch_historical_data_as_models(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: i64,
        interval: &str,
        from_date: &str,
        to_date: &str,
        symbol: &str,
        exchange: &str,
        include_oi: bool,
    ) -> Result<Vec<CreateHistoricalData>> {
        let url = format!(
            "{}/instruments/historical/{}/{}",
            self.base_url, instrument_token, interval
        );

        debug!("Fetching data from URL: {}", url);

        let mut query_params = vec![
            ("from", from_date),
            ("to", to_date),
        ];

        if include_oi {
            query_params.push(("oi", "1"));
        }

        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", api_key, access_token))
            .query(&query_params)
            .send()
            .await
            .context("Failed to send historical data request")?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!("API Error {}: {}", status, text));
        }

        let json_data: KiteHistoricalResponse = response.json().await
            .context("Failed to parse historical data response")?;

        if json_data.status != "success" {
            return Err(anyhow::anyhow!("API returned error status: {}", json_data.status));
        }

        let mut historical_data = Vec::new();

        for candle_data in &json_data.data.candles {
            if let Some(candle_array) = candle_data.as_array() {
                if candle_array.len() < 6 {
                    warn!("Invalid candle data: {:?}", candle_array);
                    continue;
                }

                // Parse timestamp
                let timestamp_str = candle_array[0].as_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid timestamp format"))?;
                
                let timestamp = DateTime::parse_from_rfc3339(timestamp_str)
                    .or_else(|_| DateTime::parse_from_str(timestamp_str, "%Y-%m-%dT%H:%M:%S%z"))
                    .context("Failed to parse timestamp")?
                    .with_timezone(&Utc);

                // Parse OHLCV data with better error handling
                let open = parse_decimal_from_json(&candle_array[1])?;
                let high = parse_decimal_from_json(&candle_array[2])?;
                let low = parse_decimal_from_json(&candle_array[3])?;
                let close = parse_decimal_from_json(&candle_array[4])?;
                let volume = candle_array[5].as_i64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid volume format"))?;

                // Parse OI if available
                let oi = if candle_array.len() > 6 {
                    candle_array[6].as_i64()
                } else {
                    None
                };

                let data = CreateHistoricalData {
                    instrument_token,
                    symbol: symbol.to_string(),
                    exchange: exchange.to_string(),
                    interval: interval.to_string(),
                    timestamp,
                    open,
                    high,
                    low,
                    close,
                    volume,
                    oi,
                };

                historical_data.push(data);
            }
        }

        debug!("Parsed {} candles for instrument {}", historical_data.len(), instrument_token);
        Ok(historical_data)
    }

    /// Fetch historical data as models with continuous parameter for futures
    pub async fn fetch_historical_data_as_models_with_continuous(
        &self,
        api_key: &str,
        access_token: &str,
        instrument_token: i64,
        interval: &str,
        from_date: &str,
        to_date: &str,
        symbol: &str,
        exchange: &str,
        include_oi: bool,
        continuous: bool,
    ) -> Result<Vec<CreateHistoricalData>> {
        let url = format!(
            "{}/instruments/historical/{}/{}",
            self.base_url, instrument_token, interval
        );

        debug!("Fetching continuous data from URL: {}", url);

        let mut query_params = vec![
            ("from", from_date),
            ("to", to_date),
        ];

        if include_oi {
            query_params.push(("oi", "1"));
        }

        if continuous {
            query_params.push(("continuous", "1"));
        }

        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", api_key, access_token))
            .query(&query_params)
            .send()
            .await
            .context("Failed to send historical data request")?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!("API Error {}: {}", status, text));
        }

        let json_data: KiteHistoricalResponse = response.json().await
            .context("Failed to parse historical data response")?;

        if json_data.status != "success" {
            return Err(anyhow::anyhow!("API returned error status: {}", json_data.status));
        }

        let mut historical_data = Vec::new();

        for candle_data in &json_data.data.candles {
            if let Some(candle_array) = candle_data.as_array() {
                if candle_array.len() < 6 {
                    warn!("Invalid candle data: {:?}", candle_array);
                    continue;
                }

                // Parse timestamp
                let timestamp_str = candle_array[0].as_str()
                    .ok_or_else(|| anyhow::anyhow!("Invalid timestamp format"))?;
                
                let timestamp = DateTime::parse_from_rfc3339(timestamp_str)
                    .or_else(|_| DateTime::parse_from_str(timestamp_str, "%Y-%m-%dT%H:%M:%S%z"))
                    .context("Failed to parse timestamp")?
                    .with_timezone(&Utc);

                let open = candle_array[1].as_f64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid open price"))?;
                let high = candle_array[2].as_f64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid high price"))?;
                let low = candle_array[3].as_f64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid low price"))?;
                let close = candle_array[4].as_f64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid close price"))?;
                let volume = candle_array[5].as_u64()
                    .ok_or_else(|| anyhow::anyhow!("Invalid volume"))?;

                let oi = if candle_array.len() > 6 {
                    candle_array[6].as_u64()
                } else {
                    None
                };

                let data = CreateHistoricalData {
                    instrument_token: instrument_token,
                    symbol: symbol.to_string(),
                    exchange: exchange.to_string(),
                    interval: interval.to_string(),
                    timestamp,
                    open: rust_decimal::Decimal::from_f64(open)
                        .ok_or_else(|| anyhow::anyhow!("Invalid open price conversion"))?,
                    high: rust_decimal::Decimal::from_f64(high)
                        .ok_or_else(|| anyhow::anyhow!("Invalid high price conversion"))?,
                    low: rust_decimal::Decimal::from_f64(low)
                        .ok_or_else(|| anyhow::anyhow!("Invalid low price conversion"))?,
                    close: rust_decimal::Decimal::from_f64(close)
                        .ok_or_else(|| anyhow::anyhow!("Invalid close price conversion"))?,
                    volume: volume as i64,
                    oi: oi.map(|v| v as i64),
                };

                historical_data.push(data);
            }
        }

        debug!("Parsed {} candles for instrument {}", historical_data.len(), instrument_token);
        Ok(historical_data)
    }

    /// Fetch daily data for specific date range
    pub async fn fetch_daily_data_range(
        &self,
        api_key: &str,
        access_token: &str,
        assets: &[UnderlyingAsset],
        from_date: DateTime<Utc>,
        to_date: DateTime<Utc>,
        historical_repo: &HistoricalDataRepository,
    ) -> Result<FetchSummary> {
        let from_str = from_date.format("%Y-%m-%d 00:00:00").to_string();
        let to_str = to_date.format("%Y-%m-%d 23:59:59").to_string();

        info!("Fetching daily data for {} assets from {} to {}", 
              assets.len(), from_str, to_str);

        self.fetch_daily_data_for_all_assets(
            api_key,
            access_token,
            assets,
            (to_date - from_date).num_days() as u32,
            historical_repo,
            10, // Batch size
            200, // Delay in ms
        ).await
    }
}

/// Contract expiry and rollover tracking
pub struct ContractTracker {
    contracts: HashMap<String, Vec<FuturesContract>>,
}

impl ContractTracker {
    pub fn new() -> Self {
        Self {
            contracts: HashMap::new(),
        }
    }

    /// Process instruments and classify contracts by type
    pub fn process_contracts(&mut self, instruments: &[crate::kite::instruments::Instrument]) {
        self.contracts.clear();

        // Group by underlying symbol
        let mut grouped: HashMap<String, Vec<&crate::kite::instruments::Instrument>> = HashMap::new();
        
        for instrument in instruments {
            if instrument.instrument_type == "FUT" && 
               (instrument.segment == "NFO-FUT" || instrument.segment == "BFO-FUT") {
                
                let underlying = self.extract_underlying_symbol(&instrument.tradingsymbol);
                grouped.entry(underlying).or_default().push(instrument);
            }
        }

        // Process each underlying and classify contracts
        for (underlying, mut contracts) in grouped {
            // Sort by expiry date
            contracts.sort_by(|a, b| {
                let default_expiry = String::new();
                let expiry_a = a.expiry.as_ref().unwrap_or(&default_expiry);
                let expiry_b = b.expiry.as_ref().unwrap_or(&default_expiry);
                expiry_a.cmp(expiry_b)
            });

            let mut futures_contracts = Vec::new();
            
            for (index, instrument) in contracts.iter().enumerate() {
                if let Some(expiry_str) = &instrument.expiry {
                    if let Ok(expiry_date) = NaiveDate::parse_from_str(expiry_str, "%Y-%m-%d") {
                        let contract_type = match index {
                            0 => ContractType::Current,
                            1 => ContractType::Next,
                            2 => ContractType::Far,
                            _ => continue, // Skip beyond far month
                        };

                        let contract = FuturesContract {
                            instrument_token: instrument.instrument_token,
                            exchange_token: instrument.exchange_token,
                            trading_symbol: instrument.tradingsymbol.clone(),
                            underlying_symbol: underlying.clone(),
                            name: instrument.name.clone(),
                            expiry_date,
                            contract_type,
                            lot_size: instrument.lot_size,
                            tick_size: instrument.tick_size,
                            is_active: true,
                            segment: instrument.segment.clone(),
                            exchange: instrument.exchange.clone(),
                        };

                        futures_contracts.push(contract);
                    }
                }
            }

            if !futures_contracts.is_empty() {
                self.contracts.insert(underlying, futures_contracts);
            }
        }

        info!("📊 Processed contracts for {} underlying assets", self.contracts.len());
    }

    /// Get contracts by type
    pub fn get_contracts_by_type(&self, contract_type: ContractType) -> Vec<&FuturesContract> {
        self.contracts
            .values()
            .flatten()
            .filter(|c| c.contract_type == contract_type)
            .collect()
    }

    /// Get all contracts for a specific underlying
    pub fn get_contracts_for_underlying(&self, underlying: &str) -> Option<&Vec<FuturesContract>> {
        self.contracts.get(underlying)
    }

    /// Check for contracts nearing expiry (within N days)
    pub fn get_expiring_contracts(&self, days_ahead: u32) -> Vec<&FuturesContract> {
        let threshold_date = Utc::now().naive_utc().date() + chrono::Duration::days(days_ahead as i64);
        
        self.contracts
            .values()
            .flatten()
            .filter(|c| c.expiry_date <= threshold_date && c.is_active)
            .collect()
    }

    /// Get next rollover dates
    pub fn get_rollover_schedule(&self) -> HashMap<String, Vec<(ContractType, NaiveDate)>> {
        let mut schedule = HashMap::new();

        for (underlying, contracts) in &self.contracts {
            let mut dates = Vec::new();
            for contract in contracts {
                dates.push((contract.contract_type.clone(), contract.expiry_date));
            }
            dates.sort_by_key(|(_, date)| *date);
            schedule.insert(underlying.clone(), dates);
        }

        schedule
    }

    /// Extract underlying symbol from trading symbol
    fn extract_underlying_symbol(&self, trading_symbol: &str) -> String {
        // For futures: RELIANCE25JULFUT -> RELIANCE
        if let Some(pos) = trading_symbol.find(char::is_numeric) {
            trading_symbol[..pos].to_string()
        } else {
            trading_symbol.to_string()
        }
    }

    /// Get current month contracts (most active)
    pub fn get_current_month_contracts(&self) -> Vec<&FuturesContract> {
        self.get_contracts_by_type(ContractType::Current)
    }

    /// Get statistics
    pub fn get_statistics(&self) -> HashMap<String, usize> {
        let mut stats = HashMap::new();
        
        let total_underlyings = self.contracts.len();
        let current_contracts = self.get_contracts_by_type(ContractType::Current).len();
        let next_contracts = self.get_contracts_by_type(ContractType::Next).len();
        let far_contracts = self.get_contracts_by_type(ContractType::Far).len();
        let expiring_soon = self.get_expiring_contracts(7).len(); // Within 7 days

        stats.insert("total_underlyings".to_string(), total_underlyings);
        stats.insert("current_month_contracts".to_string(), current_contracts);
        stats.insert("next_month_contracts".to_string(), next_contracts);
        stats.insert("far_month_contracts".to_string(), far_contracts);
        stats.insert("expiring_within_7_days".to_string(), expiring_soon);

        stats
    }
}

/// Summary of fetch operations
#[derive(Debug, Clone)]
pub struct FetchSummary {
    pub success: usize,
    pub failed: usize,
    pub skipped: usize,
    pub no_data: usize,
    pub total_candles: usize,
}

impl FetchSummary {
    pub fn new() -> Self {
        Self {
            success: 0,
            failed: 0,
            skipped: 0,
            no_data: 0,
            total_candles: 0,
        }
    }

    pub fn total_processed(&self) -> usize {
        self.success + self.failed + self.skipped + self.no_data
    }

    pub fn log_summary(&self) {
        info!("📊 Fetch Summary:");
        info!("   ✅ Success: {}", self.success);
        info!("   ❌ Failed: {}", self.failed);
        info!("   ⏭️ Skipped: {}", self.skipped);
        info!("   📭 No Data: {}", self.no_data);
        info!("   📈 Total Candles: {}", self.total_candles);
        info!("   🔢 Total Processed: {}", self.total_processed());
    }
}

/// Helper function to parse decimal values from JSON
fn parse_decimal_from_json(value: &serde_json::Value) -> Result<rust_decimal::Decimal> {
    use rust_decimal::Decimal;
    use std::str::FromStr;

    match value {
        serde_json::Value::Number(n) => {
            let s = n.to_string();
            Decimal::from_str(&s)
                .context("Failed to parse decimal from number")
        }
        serde_json::Value::String(s) => {
            Decimal::from_str(s)
                .context("Failed to parse decimal from string")
        }
        _ => Err(anyhow::anyhow!("Invalid decimal format: {:?}", value))
    }
}

/// Date utility functions for historical data
pub mod date_utils {
    use super::*;
    use chrono::{Weekday, Datelike};

    /// Get the last N trading days (excluding weekends)
    pub fn get_last_trading_days(days: i64) -> Vec<DateTime<Utc>> {
        let mut dates = Vec::new();
        let mut current = Utc::now();
        let mut count = 0;

        while count < days {
            // Skip weekends (NSE is closed)
            if !is_weekend(current) {
                dates.push(current);
                count += 1;
            }
            current = current - Duration::days(1);
        }

        dates.reverse(); // Return in chronological order
        dates
    }

    /// Get date range for the last N days
    pub fn get_date_range(days_back: i64) -> (DateTime<Utc>, DateTime<Utc>) {
        let to_date = Utc::now();
        let from_date = to_date - Duration::days(days_back);
        (from_date, to_date)
    }

    /// Check if a date is a weekend
    pub fn is_weekend(date: DateTime<Utc>) -> bool {
        matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
    }

    /// Check if a date is a likely trading day
    pub fn is_likely_trading_day(date: DateTime<Utc>) -> bool {
        !is_weekend(date) // TODO: Add holiday calendar
    }

    /// Get the most recent trading day
    pub fn get_last_trading_day() -> DateTime<Utc> {
        let mut date = Utc::now();
        while is_weekend(date) {
            date = date - Duration::days(1);
        }
        date
    }

    /// Get business days between two dates
    pub fn count_business_days(from: DateTime<Utc>, to: DateTime<Utc>) -> i64 {
        let mut count = 0;
        let mut current = from;
        
        while current <= to {
            if !is_weekend(current) {
                count += 1;
            }
            current = current + Duration::days(1);
        }
        
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_parse_decimal_from_json() {
        let num_value = serde_json::Value::Number(serde_json::Number::from_f64(123.45).unwrap());
        let result = parse_decimal_from_json(&num_value);
        assert!(result.is_ok());

        let str_value = serde_json::Value::String("123.45".to_string());
        let result = parse_decimal_from_json(&str_value);
        assert!(result.is_ok());
    }

    #[test]
    fn test_fetch_summary() {
        let mut summary = FetchSummary::new();
        summary.success = 10;
        summary.failed = 2;
        summary.skipped = 5;
        
        assert_eq!(summary.total_processed(), 17);
    }

    #[test]
    fn test_date_utils() {
        use super::date_utils::*;
        
        let weekend = Utc.with_ymd_and_hms(2024, 1, 6, 12, 0, 0).unwrap(); // Saturday
        assert!(is_weekend(weekend));
        
        let weekday = Utc.with_ymd_and_hms(2024, 1, 8, 12, 0, 0).unwrap(); // Monday
        assert!(!is_weekend(weekday));
        
        let trading_days = get_last_trading_days(5);
        assert!(trading_days.len() <= 5);
        
        // All returned days should be weekdays
        for day in trading_days {
            assert!(!is_weekend(day));
        }
    }
}
