use anyhow::Result;
use reqwest;
use serde_json;
use dotenvy::dotenv;
use std::env;

#[tokio::main]
async fn main() -> Result<()> {
    // Load environment variables
    dotenv().ok();
    
    let api_key = env::var("KITE_API_KEY")
        .expect("KITE_API_KEY environment variable not set");
    let access_token = env::var("KITE_ACCESS_TOKEN")
        .expect("KITE_ACCESS_TOKEN environment variable not set");

    println!("🔍 Looking up instrument token 738561");
    println!("===========================================");

    let client = reqwest::Client::new();
    
    // Fetch instruments list
    let response = client
        .get("https://api.kite.trade/instruments")
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", api_key, access_token))
        .send()
        .await?;

    if response.status().is_success() {
        let csv_text = response.text().await?;
        
        // Parse CSV and find our token
        for line in csv_text.lines() {
            if line.contains("738561") {
                println!("Found instrument: {}", line);
                
                // Parse CSV fields
                let fields: Vec<&str> = line.split(',').collect();
                if fields.len() >= 3 {
                    println!("  Token: {}", fields[0]);
                    println!("  Exchange Token: {}", fields[1]);
                    println!("  Trading Symbol: {}", fields[2]);
                    if fields.len() > 3 {
                        println!("  Name: {}", fields[3]);
                    }
                    if fields.len() > 5 {
                        println!("  Exchange: {}", fields[11]);
                        println!("  Instrument Type: {}", fields[9]);
                    }
                }
                break;
            }
        }
    } else {
        println!("❌ Failed to fetch instruments: {}", response.status());
    }

    // Also test what recent data looks like for both tokens
    println!("\n🔍 Testing recent data (last 30 days)");
    println!("===========================================");

    // Test token 738561 for recent data
    let response1 = client
        .get("https://api.kite.trade/instruments/historical/738561/day")
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", api_key, access_token))
        .query(&[
            ("from", "2025-06-15"),
            ("to", "2025-07-15"),
            ("oi", "1")
        ])
        .send()
        .await?;

    if response1.status().is_success() {
        let json_data: serde_json::Value = response1.json().await?;
        if let Some(candles) = json_data["data"]["candles"].as_array() {
            println!("Token 738561 recent data: {} candles", candles.len());
        }
    }

    // Test RELIANCE token for recent data
    let response2 = client
        .get("https://api.kite.trade/instruments/historical/13677826/day")
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", api_key, access_token))
        .query(&[
            ("from", "2025-06-15"),
            ("to", "2025-07-15"),
            ("oi", "1")
        ])
        .send()
        .await?;

    if response2.status().is_success() {
        let json_data: serde_json::Value = response2.json().await?;
        if let Some(candles) = json_data["data"]["candles"].as_array() {
            println!("Token 13677826 (RELIANCE) recent data: {} candles", candles.len());
        }
    }

    Ok(())
}
