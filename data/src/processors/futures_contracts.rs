use anyhow::Result;
use chrono::{Utc, NaiveDate, Datelike};
use std::collections::HashMap;
use tracing::{info, warn, debug};
use crate::kite::instruments::{Instrument, InstrumentManager};

/// Represents a futures contract with its classification
#[derive(Debug, Clone)]
pub struct FuturesContract {
    pub instrument_token: i64,
    pub exchange_token: i64,
    pub trading_symbol: String,
    pub underlying_symbol: String,
    pub expiry_date: NaiveDate,
    pub lot_size: i32,
    pub tick_size: f64,
    pub contract_type: ContractType,
}

/// Classification of futures contracts by expiry month
#[derive(Debug, Clone, PartialEq)]
pub enum ContractType {
    Current,  // Current month expiry
    Next,     // Next month expiry  
    Far,      // Far month expiry (usually 3rd month)
}

/// Manager for categorizing futures contracts by expiry
pub struct FuturesContractManager {
    instrument_manager: InstrumentManager,
}

impl FuturesContractManager {
    pub fn new() -> Self {
        Self {
            instrument_manager: InstrumentManager::new(),
        }
    }

    /// Fetch and categorize all futures contracts by underlying asset
    pub async fn get_categorized_futures(&self, api_key: &str, access_token: &str) -> Result<HashMap<String, FuturesTokens>> {
        info!("🔄 Fetching and categorizing futures contracts...");
        
        // Get all instruments
        let instruments = self.instrument_manager.fetch_instruments(api_key, access_token).await?;
        
        // Filter for futures only
        let futures_instruments: Vec<Instrument> = instruments
            .into_iter()
            .filter(|inst| {
                inst.instrument_type == "FUT" && 
                (inst.segment == "NFO-FUT" || inst.segment == "BFO-FUT") &&
                inst.expiry.is_some()
            })
            .collect();

        info!("📊 Found {} futures contracts", futures_instruments.len());

        // Parse and categorize contracts
        let mut contracts_by_underlying: HashMap<String, Vec<FuturesContract>> = HashMap::new();
        
        for instrument in futures_instruments {
            if let Some(contract) = self.parse_futures_contract(&instrument)? {
                let underlying = contract.underlying_symbol.clone();
                contracts_by_underlying
                    .entry(underlying)
                    .or_insert_with(Vec::new)
                    .push(contract);
            }
        }

        // Categorize contracts for each underlying
        let mut result = HashMap::new();
        for (underlying, mut contracts) in contracts_by_underlying {
            // Sort by expiry date (nearest first)
            contracts.sort_by(|a, b| a.expiry_date.cmp(&b.expiry_date));
            
            let tokens = self.categorize_contracts(contracts)?;
            if tokens.has_any_contract() {
                result.insert(underlying, tokens);
            }
        }

        info!("✅ Categorized futures for {} underlying assets", result.len());
        Ok(result)
    }

    /// Parse a single instrument into a FuturesContract
    fn parse_futures_contract(&self, instrument: &Instrument) -> Result<Option<FuturesContract>> {
        let expiry_str = match &instrument.expiry {
            Some(exp) => exp,
            None => return Ok(None),
        };

        // Parse expiry date (format: "2025-07-25")
        let expiry_date = match NaiveDate::parse_from_str(expiry_str, "%Y-%m-%d") {
            Ok(date) => date,
            Err(_) => {
                warn!("⚠️ Invalid expiry date format for {}: {}", instrument.tradingsymbol, expiry_str);
                return Ok(None);
            }
        };

        // Extract underlying symbol
        let underlying_symbol = self.instrument_manager
            .extract_underlying_symbol(&instrument.tradingsymbol, &instrument.instrument_type);

        let contract = FuturesContract {
            instrument_token: instrument.instrument_token as i64,
            exchange_token: instrument.exchange_token as i64,
            trading_symbol: instrument.tradingsymbol.clone(),
            underlying_symbol,
            expiry_date,
            lot_size: instrument.lot_size as i32,
            tick_size: instrument.tick_size,
            contract_type: ContractType::Current, // Will be set properly later
        };

        Ok(Some(contract))
    }

    /// Categorize contracts into current, next, and far month
    fn categorize_contracts(&self, mut contracts: Vec<FuturesContract>) -> Result<FuturesTokens> {
        let now = Utc::now().naive_utc().date();
        
        // Filter only future expiries (not expired)
        contracts.retain(|c| c.expiry_date > now);
        
        if contracts.is_empty() {
            return Ok(FuturesTokens::default());
        }

        // Sort by expiry date
        contracts.sort_by(|a, b| a.expiry_date.cmp(&b.expiry_date));

        let mut tokens = FuturesTokens::default();
        
        // Get unique months (year-month combinations)
        let mut unique_months: Vec<(i32, u32)> = Vec::new();
        for contract in &contracts {
            let year_month = (contract.expiry_date.year(), contract.expiry_date.month());
            if !unique_months.contains(&year_month) {
                unique_months.push(year_month);
            }
        }
        
        // Sort months chronologically
        unique_months.sort();

        debug!("📅 Found {} unique expiry months for contracts", unique_months.len());

        // Assign contract types based on month position
        for contract in &mut contracts {
            let contract_month = (contract.expiry_date.year(), contract.expiry_date.month());
            
            if let Some(month_index) = unique_months.iter().position(|&m| m == contract_month) {
                match month_index {
                    0 => {
                        // Current month (nearest expiry)
                        if tokens.current_month.is_none() {
                            tokens.current_month = Some(contract.instrument_token);
                            debug!("📋 Current month: {} ({})", contract.trading_symbol, contract.expiry_date);
                        }
                    },
                    1 => {
                        // Next month
                        if tokens.next_month.is_none() {
                            tokens.next_month = Some(contract.instrument_token);
                            debug!("📋 Next month: {} ({})", contract.trading_symbol, contract.expiry_date);
                        }
                    },
                    2 => {
                        // Far month
                        if tokens.far_month.is_none() {
                            tokens.far_month = Some(contract.instrument_token);
                            debug!("📋 Far month: {} ({})", contract.trading_symbol, contract.expiry_date);
                        }
                    },
                    _ => {
                        // Beyond far month - ignore for now
                        debug!("📋 Skipping beyond far month: {} ({})", contract.trading_symbol, contract.expiry_date);
                    }
                }
            }
        }

        Ok(tokens)
    }
}

/// Holds the instrument tokens for different futures contract months
#[derive(Debug, Clone, Default)]
pub struct FuturesTokens {
    pub current_month: Option<i64>,
    pub next_month: Option<i64>,
    pub far_month: Option<i64>,
}

impl FuturesTokens {
    /// Check if any contract token is available
    pub fn has_any_contract(&self) -> bool {
        self.current_month.is_some() || self.next_month.is_some() || self.far_month.is_some()
    }

    /// Get count of available contracts
    pub fn contract_count(&self) -> usize {
        let mut count = 0;
        if self.current_month.is_some() { count += 1; }
        if self.next_month.is_some() { count += 1; }
        if self.far_month.is_some() { count += 1; }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_futures_tokens_has_any_contract() {
        let tokens = FuturesTokens {
            current_month: Some(123456),
            next_month: None,
            far_month: None,
        };
        assert!(tokens.has_any_contract());
        assert_eq!(tokens.contract_count(), 1);
    }

    #[test]
    fn test_futures_tokens_empty() {
        let tokens = FuturesTokens::default();
        assert!(!tokens.has_any_contract());
        assert_eq!(tokens.contract_count(), 0);
    }
}
