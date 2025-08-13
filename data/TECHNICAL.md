# Technical Documentation

## 🏗️ Architecture Deep Dive

### Code Organization

```
data/src/
├── lib.rs                  # Library exports
├── config.rs              # Environment configuration
├── kite/
│   ├── mod.rs             # Module declarations
│   ├── auth.rs            # OAuth & token validation
│   ├── client.rs          # HTTP client wrapper
│   └── instruments.rs     # CSV parsing & filtering
└── bin/
    ├── auto_auth.rs       # OAuth automation server
    └── fo_instruments.rs  # CLI interface
```

## 🔐 Authentication Flow

### OAuth 2.0 Implementation

```rust
// 1. Start local server
let server = warp::serve(routes).run(([127, 0, 0, 1], 4004));

// 2. Generate OAuth URL
let login_url = format!(
    "https://kite.trade/connect/login?api_key={}&v=3",
    api_key
);

// 3. Handle callback
async fn handle_callback(params: HashMap<String, String>) -> Result<impl Reply, Rejection> {
    if let Some(request_token) = params.get("request_token") {
        // Generate access token using request_token + api_secret + checksum
    }
}
```

### Token Validation
```rust
pub async fn validate_access_token(&self, access_token: &str) -> Result<bool> {
    let response = self.client
        .get(&format!("{}/user/profile", self.base_url))
        .header("Authorization", format!("token {}:{}", self.api_key, access_token))
        .header("X-Kite-Version", "3")
        .send()
        .await?;
    
    Ok(response.status().is_success())
}
```

## 📊 Data Processing Pipeline

### 1. CSV Download
```rust
pub async fn fetch_instruments(&self, api_key: &str, access_token: &str) -> Result<Vec<Instrument>> {
    let url = format!("{}/instruments", self.base_url);
    
    let response = self.client
        .get(&url)
        .header("X-Kite-Version", "3")
        .header("Authorization", format!("token {}:{}", api_key, access_token))
        .send()
        .await?;

    let csv_content = response.text().await?;
    self.parse_instruments_csv(&csv_content)
}
```

### 2. CSV Parsing
```rust
fn parse_instruments_csv(&self, csv_content: &str) -> Result<Vec<Instrument>> {
    let mut instruments = Vec::new();
    let mut csv_reader = csv::Reader::from_reader(csv_content.as_bytes());
    
    for result in csv_reader.records() {
        let record = result?;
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
    
    Ok(instruments)
}
```

### 3. Futures Filtering
```rust
pub fn filter_fo_instruments<'a>(&self, instruments: &'a [Instrument]) -> Vec<&'a Instrument> {
    instruments
        .iter()
        .filter(|instrument| {
            // Include only Futures from both NSE (NFO) and BSE (BFO) segments
            (instrument.segment == "NFO-FUT" || instrument.segment == "BFO-FUT") && 
            instrument.instrument_type == "FUT"
        })
        .collect()
}
```

### 4. Stock Grouping
```rust
pub fn get_fo_underlying_stocks<'a>(&self, fo_instruments: &[&'a Instrument]) -> Vec<FoStock> {
    let mut underlying_map: HashMap<String, FoStock> = HashMap::new();

    for instrument in fo_instruments {
        // Extract underlying symbol (remove month/strike from futures)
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

    stocks
}
```

## 🔧 Symbol Parsing Logic

### Futures Symbol Extraction
```rust
pub fn extract_underlying_symbol(&self, tradingsymbol: &str, instrument_type: &str) -> String {
    match instrument_type {
        "FUT" => {
            // For futures: RELIANCE25JULFUT -> RELIANCE
            if let Some(pos) = tradingsymbol.find(char::is_numeric) {
                tradingsymbol[..pos].to_string()
            } else {
                tradingsymbol.to_string()
            }
        }
        _ => tradingsymbol.to_string(),
    }
}
```

### Pattern Matching Examples
- `RELIANCE25JULFUT` → `RELIANCE`
- `NIFTY25JUL26000FUT` → `NIFTY`
- `BANKNIFTY25JUL53000FUT` → `BANKNIFTY`
- `TCS25JULFUT` → `TCS`

## 🌐 HTTP Client Configuration

### Client Setup
```rust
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
```

### Request Headers
```rust
.header("X-Kite-Version", "3")
.header("Authorization", format!("token {}:{}", api_key, access_token))
```

## 🗄️ Configuration Management

### Environment Loading
```rust
pub fn load_config() -> Result<Config> {
    // Load from parent directory
    let parent_env_path = Path::new("../.env");
    if parent_env_path.exists() {
        dotenv::from_path(parent_env_path).ok();
    }

    let config = Config {
        kite: KiteConfig {
            api_key: env::var("KITE_API_KEY")?,
            api_secret: env::var("KITE_API_SECRET")?,
            access_token: env::var("KITE_ACCESS_TOKEN").ok(),
        },
        timescaledb: TimescaleDbConfig {
            enabled: env::var("TIMESCALEDB_ENABLED")
                .unwrap_or_else(|_| "true".to_string())
                .parse()
                .unwrap_or(true),
            url: env::var("TIMESCALEDB_URL").ok(),
        },
        questdb: QuestDbConfig {
            enabled: env::var("QUESTDB_ENABLED")
                .unwrap_or_else(|_| "true".to_string())
                .parse()
                .unwrap_or(true),
            url: env::var("QUESTDB_URL").ok(),
        },
    };

    Ok(config)
}
```

## 🎯 CLI Architecture

### Command Structure
```rust
#[derive(Parser)]
#[command(name = "fo_instruments")]
#[command(about = "F&O instruments management tool")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    List,
    Detailed,
    Stats,
}
```

### Command Handlers
```rust
async fn handle_list_stocks() -> Result<()> {
    let config = load_config()?;
    let access_token = get_valid_token(&config).await?;
    
    let instrument_manager = InstrumentManager::new();
    let instruments = instrument_manager.fetch_instruments(&config.kite.api_key, &access_token).await?;
    
    let fo_instruments = instrument_manager.filter_fo_instruments(&instruments);
    let fo_stocks = instrument_manager.get_fo_underlying_stocks(&fo_instruments);
    
    // Display logic...
}
```

## 🔄 Error Handling Strategy

### Result Types
```rust
use anyhow::Result;

// All functions return Result<T, anyhow::Error>
pub async fn fetch_instruments(&self, api_key: &str, access_token: &str) -> Result<Vec<Instrument>>
pub fn filter_fo_instruments<'a>(&self, instruments: &'a [Instrument]) -> Vec<&'a Instrument>
pub async fn validate_access_token(&self, access_token: &str) -> Result<bool>
```

### Error Propagation
```rust
// Use ? operator for automatic error propagation
let response = self.client.get(&url).send().await?;
let csv_content = response.text().await?;
let instruments = self.parse_instruments_csv(&csv_content)?;
```

### User-Friendly Messages
```rust
match auth.validate_access_token(&token).await {
    Ok(true) => token,
    Ok(false) => {
        error!("❌ Access token is invalid. Please run: cargo run --bin auto_auth run");
        return Err(anyhow::anyhow!("Invalid access token"));
    }
    Err(e) => {
        error!("❌ Error validating token: {}", e);
        return Err(e);
    }
}
```

## 📝 Logging Configuration

### Tracing Setup
```rust
use tracing::{info, error, debug};

// In main.rs or lib.rs
tracing_subscriber::fmt::init();

// Usage throughout codebase
info!("📥 Fetching instruments from Kite Connect...");
debug!("Token validation result: {} (status: {})", is_valid, response.status());
error!("❌ Access token is invalid");
```

### Log Levels
- **ERROR**: Critical failures, invalid auth
- **WARN**: Non-critical issues, deprecations  
- **INFO**: Normal operation flow, user feedback
- **DEBUG**: Detailed technical information
- **TRACE**: Very verbose debugging (unused)

## 🚀 Performance Optimizations

### CSV Parsing
- **Streaming**: Process CSV line by line
- **Pre-allocation**: `Vec::with_capacity()` for known sizes
- **Minimal copying**: Use string slices where possible

### Memory Management
- **Reference counting**: Use `&` references for filtering
- **Clone minimization**: Only clone when necessary
- **Early drops**: Release large datasets after processing

### Network Optimization
- **Connection reuse**: HTTP client connection pooling
- **Timeouts**: 30-second timeouts prevent hanging
- **Compression**: Automatic gzip decompression

## 🔮 Extension Points

### Adding New Data Sources
1. Create new module in `src/kite/`
2. Implement similar async fetch pattern
3. Add to CLI commands
4. Update configuration

### Adding Filters
```rust
pub fn filter_by_lot_size(&self, instruments: &[&Instrument], min_lot: u32) -> Vec<&Instrument> {
    instruments.iter()
        .filter(|i| i.lot_size >= min_lot)
        .cloned()
        .collect()
}
```

### Adding Export Formats
```rust
pub fn export_to_json(&self, stocks: &[FoStock]) -> Result<String> {
    serde_json::to_string_pretty(stocks).map_err(Into::into)
}

pub fn export_to_csv(&self, stocks: &[FoStock]) -> Result<String> {
    // CSV serialization logic
}
```

---

*Technical documentation for Matrix Mind Trading Agent Data Module*
