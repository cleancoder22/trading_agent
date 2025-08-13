# Matrix Mind Trading Agent - Data Module

A comprehensive Rust-based system for automated Kite Connect API authentication and NSE Futures data fetching.

## 🎯 Overview

This module provides:
- **Automated OAuth authentication** for Kite Connect API
- **Futures contracts data fetching** and filtering 
- **Clean CLI interface** for viewing market data
- **No manual browser intervention** required after initial setup

## 🚀 Quick Start

### 1. Setup Environment
```bash
# Create .env file in parent directory
cd /Users/roshank/Desktop/poc/trading_agent
cat > .env << EOF
KITE_API_KEY=your_api_key_here
KITE_API_SECRET=your_api_secret_here
EOF
```

### 2. Authenticate
```bash
cd data
cargo run --bin auto_auth run
```
- Browser opens automatically
- Login to Kite Connect
- Token saved automatically

### 3. Fetch Futures Data
```bash
# List all futures stocks
cargo run --bin fo_instruments list

# Detailed view
cargo run --bin fo_instruments detailed

# Market statistics
cargo run --bin fo_instruments stats
```

## 📊 What You Get

- **231 unique stocks** with futures contracts
- **672 total futures contracts** (current, next, far month)
- **Major indices**: NIFTY, BANKNIFTY, FINNIFTY, SENSEX
- **Blue chip stocks**: RELIANCE, TCS, HDFCBANK, ICICIBANK
- **Complete contract details**: lot sizes, expiries, tick sizes

## 🏗️ Architecture

### Components

```
data/
├── src/
│   ├── config.rs           # Environment configuration
│   ├── kite/
│   │   ├── auth.rs         # Token validation
│   │   ├── client.rs       # HTTP client
│   │   └── instruments.rs  # Data parsing & filtering
│   └── bin/
│       ├── auto_auth.rs    # OAuth automation
│       └── fo_instruments.rs # CLI interface
├── .env                    # API credentials (parent dir)
└── Cargo.toml             # Dependencies
```

### Data Flow

```
User → auto_auth → Kite Login → Token → fo_instruments → API → CSV → Filter → Display
```

## 🔐 Authentication System

### How It Works
1. **Local Server**: Starts on `localhost:4004`
2. **OAuth URL**: Generates Kite Connect login URL
3. **Browser**: Opens automatically to login page
4. **Token Capture**: Intercepts redirect with access token
5. **Auto Save**: Stores token in `.env` file
6. **Validation**: Checks token validity before API calls

### Files
- `auto_auth.rs`: OAuth automation server
- `auth.rs`: Token validation logic

## 📈 Data Fetching Engine

### Process
1. **Download**: 7MB CSV with 89,918 instruments
2. **Filter**: Extract only futures contracts (`FUT` type)
3. **Segments**: Include `NFO-FUT` (NSE) and `BFO-FUT` (BSE)
4. **Group**: Organize by underlying stock symbol
5. **Process**: Count contracts and collect expiries

### Key Functions
```rust
// Download all instruments
fetch_instruments(api_key, access_token) -> Vec<Instrument>

// Filter futures only  
filter_fo_instruments(instruments) -> Vec<&Instrument>

// Group by underlying stock
get_fo_underlying_stocks(fo_instruments) -> Vec<FoStock>
```

## 🎯 CLI Interface

### Commands

| Command | Description | Output |
|---------|-------------|---------|
| `auto_auth run` | Start OAuth flow | Token saved to .env |
| `auto_auth status` | Check auth status | User info + expiry |
| `fo_instruments list` | List futures stocks | First 20 with details |
| `fo_instruments detailed` | Full detailed view | All stocks with full info |
| `fo_instruments stats` | Market statistics | Lot sizes, distributions |

### Sample Output
```
🎯 Futures Stocks (231 stocks)
===============================================

1. RELIANCE (RELIANCE INDUSTRIES LIMITED)
   📦 Lot Size: 250
   📈 Futures Contracts: 3
   📅 Expiries: 2025-07-31, 2025-08-28, 2025-09-30

📊 Summary:
   Total Futures Stocks: 231
   Total Futures Contracts: 672
```

## 🗃️ Data Structures

### Instrument (Raw API Data)
```rust
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Instrument {
    pub instrument_token: u32,      // Unique identifier
    pub exchange_token: u32,        // Exchange-specific ID
    pub tradingsymbol: String,      // "RELIANCE25JULFUT"
    pub name: String,               // Full company name
    pub last_price: f64,            // Last traded price
    pub expiry: Option<String>,     // "2025-07-31"
    pub strike: Option<f64>,        // For options (None for futures)
    pub tick_size: f64,             // Minimum price movement
    pub lot_size: u32,              // Minimum quantity
    pub instrument_type: String,    // "FUT", "CE", "PE"
    pub segment: String,            // "NFO-FUT", "BFO-FUT"
    pub exchange: String,           // "NFO", "BFO"
}
```

### FoStock (Processed Data)
```rust
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FoStock {
    pub underlying_symbol: String,     // "RELIANCE"
    pub name: String,                  // Company name
    pub futures_count: u32,            // Number of contracts
    pub available_expiries: Vec<String>, // ["2025-07-31", "2025-08-28"]
    pub lot_size: u32,                 // Position sizing
    pub tick_size: f64,                // Price precision
}
```

## ⚙️ Configuration

### Environment Variables (.env)
```bash
# Required in parent directory: /Users/roshank/Desktop/poc/trading_agent/.env
KITE_API_KEY=your_api_key_here
KITE_API_SECRET=your_api_secret_here
KITE_ACCESS_TOKEN=auto_generated_by_auth_flow

# Optional database settings
TIMESCALEDB_URL=postgresql://user:pass@localhost/trading
QUESTDB_URL=localhost:9000
REDIS_URL=redis://localhost:6379
```

### Dependencies (Cargo.toml)
```toml
[dependencies]
tokio = { version = "1.0", features = ["full"] }
reqwest = { version = "0.11", features = ["json", "gzip"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
warp = "0.3"
csv = "1.2"
anyhow = "1.0"
tracing = "0.1"
tracing-subscriber = "0.3"
dotenv = "0.15"
chrono = { version = "0.4", features = ["serde"] }
```

## 🔧 API Details

### Kite Connect Integration

#### Authentication Headers
```
Authorization: token {api_key}:{access_token}
X-Kite-Version: 3
```

#### Key Endpoints
- **Instruments**: `GET /instruments` (CSV dump)
- **Profile**: `GET /user/profile` (user validation)
- **OAuth**: Browser-based login flow

#### Rate Limits
- **Quote APIs**: 1 req/sec per instrument
- **Instruments**: No specific limit (refreshed daily)
- **Historical**: 3 req/sec

### CSV Format
```csv
instrument_token,exchange_token,tradingsymbol,name,last_price,expiry,strike,tick_size,lot_size,instrument_type,segment,exchange
256265,1000,RELIANCE25JULFUT,RELIANCE INDUSTRIES LIMITED,2840.0,2025-07-31,,0.05,250,FUT,NFO-FUT,NFO
```

## 🚨 Error Handling

### Common Issues & Solutions

| Error | Cause | Solution |
|-------|-------|----------|
| "No access token" | Missing auth | Run `auto_auth run` |
| "Invalid token" | Expired token | Re-authenticate |
| "HTTP 403" | Wrong API key | Check .env file |
| "Connection timeout" | Network issue | Check internet |
| "CSV parse error" | API format change | Update parser |

### Logging
```bash
# Enable debug logging
RUST_LOG=debug cargo run --bin fo_instruments list

# Enable info logging (default)
RUST_LOG=info cargo run --bin auto_auth run
```

## 🔄 Automation Workflow

### Daily Usage
1. **Check Status**: `cargo run --bin auto_auth status`
2. **If expired**: `cargo run --bin auto_auth run`
3. **Fetch Data**: `cargo run --bin fo_instruments list`

### Token Management
- **Validity**: ~24 hours from generation
- **Auto-refresh**: Not implemented (manual re-auth needed)
- **Storage**: `.env` file in parent directory
- **Security**: Never commit tokens to git

## 📝 Development Notes

### Code Organization
- **Modular design**: Separate auth, data, and display concerns
- **Error handling**: Comprehensive `Result<T, E>` usage
- **Async/await**: Full async support with Tokio
- **Type safety**: Strong typing with custom structs

### Testing Strategy
- **Unit tests**: Individual function testing
- **Integration tests**: Full API workflow
- **Mock data**: Avoid API calls in tests
- **Error scenarios**: Invalid tokens, network failures

### Performance Considerations
- **CSV parsing**: ~250ms for 89K instruments
- **Memory usage**: ~50MB for full dataset
- **Network**: 7MB download per fetch
- **Caching**: No persistent cache (fresh data each run)

## 🎯 Use Cases

### Trading Strategies
- **Futures screening**: Find liquid contracts
- **Expiry management**: Track rolling dates
- **Position sizing**: Use lot size data
- **Risk management**: Monitor tick sizes

### Market Analysis
- **Sector analysis**: Group by industry
- **Volatility research**: Historical price movements
- **Liquidity assessment**: Contract availability
- **Calendar spreads**: Multiple expiry analysis

## 🔮 Future Enhancements

### Planned Features
- [ ] **Real-time data**: WebSocket integration
- [ ] **Historical data**: OHLCV candles
- [ ] **Database storage**: Persistent data layer
- [ ] **Auto-refresh**: Token renewal automation
- [ ] **Filtering options**: Custom criteria
- [ ] **Export formats**: CSV, JSON output

### Integration Points
- [ ] **Strategy engine**: Connect to trading algorithms
- [ ] **Risk management**: Position monitoring
- [ ] **Portfolio tracker**: Holdings management
- [ ] **Backtesting**: Historical simulation

## 📞 Support

### Troubleshooting
1. Check `.env` file exists in parent directory
2. Verify API credentials are correct
3. Ensure internet connectivity
4. Check Kite Connect API status

### Resources
- [Kite Connect Documentation](https://kite.trade/docs/connect/v3/)
- [Rust Documentation](https://doc.rust-lang.org/)
- [Matrix Mind GitHub](https://github.com/cleancoder22/matrix_mind)

---

**Built with ❤️ using Rust and Kite Connect API v3**

**Supported Sources:**
- Yahoo Finance (free tier)
- Alpha Vantage (API key required)
- Polygon.io (premium)
- IEX Cloud (premium)

### `models/`
Data structures and types:

```rust
// Example structures
pub struct Ticker {
    pub symbol: String,
    pub exchange: String,
    pub asset_type: AssetType,
}

pub struct OHLCV {
    pub symbol: String,
    pub timestamp: DateTime<Utc>,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: u64,
}

pub struct MarketTick {
    pub symbol: String,
    pub timestamp: DateTime<Utc>,
    pub price: Decimal,
    pub volume: u32,
    pub bid: Option<Decimal>,
    pub ask: Option<Decimal>,
}
```

### `processors/`
- Data validation and cleaning
- Format normalization
- Outlier detection
- Data enrichment

### `storage/`
Database abstraction layer:

```rust
// Repository pattern
pub trait MarketDataRepository {
    async fn save_ohlcv(&self, data: &[OHLCV]) -> Result<()>;
    async fn get_ohlcv(&self, symbol: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<OHLCV>>;
    async fn save_tick(&self, tick: &MarketTick) -> Result<()>;
}
```

### `streaming/`
- WebSocket connections for real-time data
- Event-driven data processing
- Pub/Sub messaging
- Real-time data distribution

## Development Setup

### Prerequisites

1. **Rust** (latest stable)
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **Docker & Docker Compose** (for local databases)

3. **Database Setup**
   ```bash
   # Start local development stack
   docker-compose up -d
   
   # Includes:
   # - QuestDB on port 9000
   # - TimescaleDB on port 5432
   # - Redis on port 6379
   ```

### Environment Configuration

Create `.env` file:
```env
# Database URLs
QUESTDB_URL=http://localhost:9000
TIMESCALEDB_URL=postgresql://user:pass@localhost:5432/matrix_mind
REDIS_URL=redis://localhost:6379

# API Keys
ALPHA_VANTAGE_API_KEY=your_key_here
POLYGON_API_KEY=your_key_here

# Configuration
LOG_LEVEL=info
RUST_LOG=matrix_mind_data=debug
```

### Running the Service

```bash
# Development with hot reload
cargo watch -x run

# Production build
cargo build --release
./target/release/matrix_mind_data

# Run tests
cargo test

# Run with logging
RUST_LOG=debug cargo run
```

## API Endpoints

### Health Check
```
GET /health
Response: {"status": "healthy", "timestamp": "2025-07-11T10:00:00Z"}
```

### Market Data
```
GET /api/v1/data/{symbol}/ohlcv?from=2025-01-01&to=2025-07-11
GET /api/v1/data/{symbol}/current
POST /api/v1/data/fetch/{symbol}
```

### Real-time WebSocket
```
ws://localhost:8080/ws/market/{symbol}
```

## Data Flow Examples

### Historical Data Ingestion
```
Market API → Fetcher → Processor → TimescaleDB
                              ↓
                            Redis (Cache)
```

### Real-time Data Flow
```
WebSocket → Streaming → QuestDB (Immediate)
                   ↓
                Redis (Pub/Sub) → Clients
```

## Performance Considerations

### Optimization Strategies
- Connection pooling for databases
- Batch inserts for historical data
- Async/await for concurrent operations
- Memory-mapped files for large datasets
- Compression for network transfers

### Monitoring Metrics
- Data ingestion rate (records/second)
- API response times
- Database connection health
- Cache hit ratios
- Error rates by data source

## Error Handling

### Retry Strategies
- Exponential backoff for API calls
- Circuit breaker pattern for external services
- Dead letter queues for failed messages
- Graceful degradation on partial failures

### Logging
- Structured logging with tracing
- Request correlation IDs
- Performance metrics
- Error context preservation

## Testing Strategy

### Unit Tests
```bash
cargo test --lib
```

### Integration Tests
```bash
cargo test --test integration
```

### Load Testing
- Benchmark data ingestion rates
- Stress test database connections
- Validate real-time performance

## Future Enhancements

### Phase 2 Features
- Elasticsearch integration for news data
- Apache Kafka for high-volume streaming
- Machine learning feature preprocessing
- Multi-region deployment support

### Scalability Improvements
- Horizontal scaling with load balancers
- Database sharding strategies
- CDN for static market data
- Message queue clustering

---

**Technology Stack**: Rust, QuestDB, TimescaleDB, Redis  
**Last Updated**: July 11, 2025  
**Maintainer**: Matrix Mind Team
