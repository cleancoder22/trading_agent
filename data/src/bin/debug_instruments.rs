use anyhow::{Context, Result};
use matrix_mind_data::kite::instruments::InstrumentManager;
use std::env;
use std::collections::HashMap;
use tracing::{info, warn, error, debug};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    // Load environment variables from parent .env file
    let env_path = std::path::Path::new("../.env");
    if env_path.exists() {
        dotenvy::from_path(env_path).context("Failed to load .env file from parent directory")?;
        info!("🔧 Loaded environment variables from parent .env file");
    }

    info!("🚀 Debug Instruments Analysis");

    // Get API key and access token from environment
    let api_key = env::var("KITE_API_KEY")
        .context("KITE_API_KEY environment variable not set")?;
    
    let access_token = env::var("KITE_ACCESS_TOKEN")
        .context("KITE_ACCESS_TOKEN environment variable not set")?;

    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&api_key, &access_token).await?;
    
    info!("📊 Total instruments: {}", instruments.len());

    // Analyze segments
    let mut segments: HashMap<String, u32> = HashMap::new();
    let mut instrument_types: HashMap<String, u32> = HashMap::new();
    let mut futures_examples = Vec::new();

    for inst in &instruments {
        *segments.entry(inst.segment.clone()).or_insert(0) += 1;
        *instrument_types.entry(inst.instrument_type.clone()).or_insert(0) += 1;
        
        // Collect some futures examples
        if inst.instrument_type == "FUT" && futures_examples.len() < 10 {
            futures_examples.push(inst);
        }
    }

    info!("📋 Segments found:");
    for (segment, count) in segments {
        info!("  - {}: {}", segment, count);
    }

    info!("📋 Instrument types found:");
    for (inst_type, count) in instrument_types {
        info!("  - {}: {}", inst_type, count);
    }

    info!("📋 Sample futures instruments:");
    for inst in futures_examples {
        info!("  - {}: {} ({}), Expiry: {:?}", 
              inst.tradingsymbol, 
              inst.segment, 
              inst.instrument_type,
              inst.expiry);
    }

    // Check for specific underlying assets
    let test_symbols = vec!["RELIANCE", "NIFTY", "BANKNIFTY"];
    for symbol in test_symbols {
        let matching: Vec<_> = instruments
            .iter()
            .filter(|inst| {
                inst.tradingsymbol.contains(symbol) && 
                inst.instrument_type == "FUT"
            })
            .take(5)
            .collect();
            
        info!("📋 {} futures contracts (showing first 5):", symbol);
        for inst in matching {
            info!("  - {}: {} ({}), Expiry: {:?}", 
                  inst.tradingsymbol, 
                  inst.segment, 
                  inst.instrument_type,
                  inst.expiry);
        }
    }

    Ok(())
}
