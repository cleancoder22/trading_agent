use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::info;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Instrument {
    pub instrument_token: u32,
    pub exchange_token: u32,
    pub tradingsymbol: String,
    pub name: String,
    pub last_price: f64,
    pub expiry: Option<String>,
    pub strike: Option<f64>,
    pub tick_size: f64,
    pub lot_size: u32,
    pub instrument_type: String,
    pub segment: String,
    pub exchange: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FoStock {
    pub underlying_symbol: String,
    pub name: String,
    pub futures_count: u32,
    pub available_expiries: Vec<String>,
    pub lot_size: u32,
    pub tick_size: f64,
}

pub struct InstrumentManager {
    client: Client,
    base_url: String,
}

impl InstrumentManager {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            base_url: "https://api.kite.trade".to_string(),
        }
    }

    /// Fetch all instruments from Kite Connect
    pub async fn fetch_instruments(&self, api_key: &str, access_token: &str) -> Result<Vec<Instrument>> {
        let url = format!("{}/instruments", self.base_url);
        
        info!("📥 Fetching instruments from Kite Connect...");
        
        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", api_key, access_token))
            .send()
            .await?;

        if response.status().is_success() {
            let csv_content = response.text().await?;
            info!("✅ Received instruments CSV data ({} bytes)", csv_content.len());
            
            self.parse_instruments_csv(&csv_content)
        } else {
            Err(anyhow::anyhow!("HTTP error: {}", response.status()))
        }
    }

    /// Parse the CSV data into Instrument structs
    fn parse_instruments_csv(&self, csv_content: &str) -> Result<Vec<Instrument>> {
        let mut instruments = Vec::new();
        let mut csv_reader = csv::Reader::from_reader(csv_content.as_bytes());
        
        for result in csv_reader.records() {
            let record = result?;
            
            // CSV format: instrument_token,exchange_token,tradingsymbol,name,last_price,expiry,strike,tick_size,lot_size,instrument_type,segment,exchange
            if record.len() >= 12 {
                let instrument = Instrument {
                    instrument_token: record[0].parse().unwrap_or(0),
                    exchange_token: record[1].parse().unwrap_or(0),
                    tradingsymbol: record[2].to_string(),
                    name: record[3].to_string(),
                    last_price: record[4].parse().unwrap_or(0.0),
                    expiry: if record[5].is_empty() { None } else { Some(record[5].to_string()) },
                    strike: if record[6].is_empty() { None } else { record[6].parse().ok() },
                    tick_size: record[7].parse().unwrap_or(0.01),
                    lot_size: record[8].parse().unwrap_or(1),
                    instrument_type: record[9].to_string(),
                    segment: record[10].to_string(),
                    exchange: record[11].to_string(),
                };
                
                instruments.push(instrument);
            }
        }
        
        info!("📊 Parsed {} total instruments", instruments.len());
        Ok(instruments)
    }

    /// Filter instruments for Futures only (no options)
    pub fn filter_fo_instruments<'a>(&self, instruments: &'a [Instrument]) -> Vec<&'a Instrument> {
        let fo_instruments: Vec<&Instrument> = instruments
            .iter()
            .filter(|instrument| {
                // Include only Futures from both NSE (NFO) and BSE (BFO) segments
                (instrument.segment == "NFO-FUT" || instrument.segment == "BFO-FUT") && 
                instrument.instrument_type == "FUT"
            })
            .collect();

        info!("🎯 Found {} Futures contracts", fo_instruments.len());
        fo_instruments
    }

    /// Get unique underlying stocks from F&O instruments
    pub fn get_fo_underlying_stocks<'a>(&self, fo_instruments: &[&'a Instrument]) -> Vec<FoStock> {
        let mut underlying_map: HashMap<String, FoStock> = HashMap::new();

        for instrument in fo_instruments {
            // Extract underlying symbol (remove month/strike from futures/options)
            let underlying_symbol = self.extract_underlying_symbol(&instrument.tradingsymbol, &instrument.instrument_type);
            
            let entry = underlying_map.entry(underlying_symbol.clone()).or_insert_with(|| FoStock {
                underlying_symbol: underlying_symbol.clone(),
                name: instrument.name.clone(),
                futures_count: 0,
                available_expiries: Vec::new(),
                lot_size: instrument.lot_size,
                tick_size: instrument.tick_size,
            });

            // Count futures only
            if instrument.instrument_type == "FUT" {
                entry.futures_count += 1;
            }

            // Collect expiries
            if let Some(ref expiry) = instrument.expiry {
                if !entry.available_expiries.contains(expiry) {
                    entry.available_expiries.push(expiry.clone());
                }
            }
        }

        // Sort expiries for each stock
        for stock in underlying_map.values_mut() {
            stock.available_expiries.sort();
        }

        let mut stocks: Vec<FoStock> = underlying_map.into_values().collect();
        stocks.sort_by(|a, b| a.underlying_symbol.cmp(&b.underlying_symbol));

        info!("📈 Found {} unique underlying stocks in F&O", stocks.len());
        stocks
    }

    /// Extract underlying symbol from trading symbol
    pub fn extract_underlying_symbol(&self, tradingsymbol: &str, instrument_type: &str) -> String {
        match instrument_type {
            "FUT" => {
                // For futures: Handle different exchange patterns
                if let Some(pos) = tradingsymbol.rfind("FUT") {
                    let without_fut = &tradingsymbol[..pos];
                    // Try NSE pattern first (25JUL, 25AUG, etc.)
                    if let Some(expiry_pos) = self.find_expiry_start(without_fut) {
                        without_fut[..expiry_pos].to_string()
                    } else {
                        // BSE pattern: SENSEX25715 -> SENSEX (remove trailing numbers)
                        self.extract_bse_underlying(without_fut)
                    }
                } else {
                    // No FUT suffix, try different patterns
                    if let Some(expiry_pos) = self.find_expiry_start(tradingsymbol) {
                        tradingsymbol[..expiry_pos].to_string()
                    } else {
                        // BSE pattern without FUT suffix
                        self.extract_bse_underlying(tradingsymbol)
                    }
                }
            }
            "CE" | "PE" => {
                // For options: RELIANCE25JUL2800CE -> RELIANCE, 360ONE25JUL500CE -> 360ONE
                if let Some(expiry_pos) = self.find_expiry_start(tradingsymbol) {
                    tradingsymbol[..expiry_pos].to_string()
                } else {
                    // Fallback to old logic for simple cases
                    if let Some(pos) = tradingsymbol.find(char::is_numeric) {
                        tradingsymbol[..pos].to_string()
                    } else {
                        tradingsymbol.to_string()
                    }
                }
            }
            _ => tradingsymbol.to_string(),
        }
    }

    /// Find where the expiry pattern starts in a trading symbol
    /// Looks for patterns like 25JUL, 25AUG, etc. (2 digits + 3 letter month)
    fn find_expiry_start(&self, symbol: &str) -> Option<usize> {
        let months = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", 
                     "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
        
        for month in &months {
            if let Some(month_pos) = symbol.find(month) {
                // Check if there are 2 digits before the month
                if month_pos >= 2 {
                    let before_month = &symbol[month_pos-2..month_pos];
                    if before_month.chars().all(|c| c.is_ascii_digit()) {
                        return Some(month_pos - 2);
                    }
                }
            }
        }
        None
    }

    /// Extract underlying for BSE-style symbols like SENSEX25715 -> SENSEX
    fn extract_bse_underlying(&self, symbol: &str) -> String {
        // For symbols like SENSEX25715, SENSEX25722, remove trailing numbers
        // But keep symbols like SENSEX50, 360ONE intact if they don't have long number suffixes
        
        // Find the last position where a letter appears
        let mut last_letter_pos = symbol.len();
        for (i, ch) in symbol.char_indices().rev() {
            if ch.is_alphabetic() {
                last_letter_pos = i + ch.len_utf8();
                break;
            }
        }
        
        // If the remaining part is all digits and longer than 2 digits, 
        // it's likely a contract identifier
        if last_letter_pos < symbol.len() {
            let suffix = &symbol[last_letter_pos..];
            if suffix.chars().all(|c| c.is_ascii_digit()) && suffix.len() > 2 {
                // Remove the long number suffix (contract identifier)
                symbol[..last_letter_pos].to_string()
            } else {
                // Keep short suffixes like "50" in SENSEX50
                symbol.to_string()
            }
        } else {
            symbol.to_string()
        }
    }
}
