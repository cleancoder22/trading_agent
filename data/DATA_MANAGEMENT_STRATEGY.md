# Data Management Strategy - Matrix Mind Trading Agent

## 📋 Overview

This document outlines the complete strategy for managing futures trading data including daily updates, historical data fetching, and contract tracking for the Matrix Mind Trading Agent.

## 🎯 Core Components

### 1. Daily Data Synchronization (`sync.rs`)

**Purpose**: Automated daily updates of market data and contract information.

#### Key Features:
- **Scheduled Sync**: Configurable daily sync at 8:30 AM IST (before market opens)
- **Batch Processing**: Processes instruments in batches to respect API rate limits  
- **Error Handling**: Comprehensive error tracking and recovery
- **Rate Limiting**: Built-in delays to prevent API throttling
- **Progress Monitoring**: Real-time sync progress and statistics

#### Sync Process:
1. **Instrument Update**: Fetch latest instruments CSV (89,918 instruments)
2. **Contract Processing**: Filter and classify 672 futures contracts
3. **Historical Data**: Sync multiple intervals (1m, 5m, 15m, daily)
4. **Rollover Tracking**: Monitor contracts nearing expiry
5. **Validation**: Verify data integrity and completeness

### 2. Historical Data Management (`historical.rs`)

**Purpose**: Fetch and manage historical OHLCV data with Open Interest.

#### Supported Intervals:
- **Minute**: `1minute` - Highest granularity for intraday analysis
- **5 Minute**: `5minute` - Common for short-term strategies  
- **15 Minute**: `15minute` - Medium-term trend analysis
- **30 Minute**: `30minute` - Swing trading timeframes
- **Daily**: `day` - Long-term analysis and backtesting

#### Data Structure:
```rust
pub struct OHLCVCandle {
    pub instrument_token: u32,     // Unique identifier
    pub timestamp: DateTime<Utc>,  // UTC timestamp
    pub interval: String,          // Data interval
    pub open: f64,                 // Opening price
    pub high: f64,                 // Highest price
    pub low: f64,                  // Lowest price  
    pub close: f64,                // Closing price
    pub volume: u64,               // Trading volume
    pub oi: Option<u64>,           // Open Interest (F&O only)
}
```

### 3. Contract Tracking System

**Purpose**: Monitor futures contract lifecycle and rollover management.

#### Contract Classification:
- **Current Month**: Most liquid, actively traded contracts
- **Next Month**: Second month contracts for rollover preparation
- **Far Month**: Third month contracts for longer-term positions

#### Key Features:
- **Expiry Monitoring**: Track contracts expiring within 7 days
- **Rollover Calendar**: Complete schedule for all underlyings
- **Liquidity Assessment**: Identify most active contracts
- **Auto-categorization**: Classify contracts by month type

## 🔄 Daily Operations Workflow

### 1. Pre-Market Sync (8:30 AM IST)

```bash
# Automated daily sync
cargo run --bin data_manager sync daily
```

**Process**:
- Fetch latest instruments (7.2MB CSV)
- Update 231 underlying assets  
- Process 672 futures contracts
- Sync historical data for active contracts
- Generate rollover alerts

### 2. Data Validation & Quality

**Checks Performed**:
- ✅ Instrument count validation (expect ~89k instruments)
- ✅ Futures contract count (expect ~670 contracts)
- ✅ Data completeness verification
- ✅ Timestamp consistency checks
- ✅ Open Interest data validation

### 3. Contract Rollover Management

**Monitoring**:
- Contracts expiring within 7 days
- Volume migration patterns  
- New contract activations
- Historical rollover dates

## 📊 Historical Data Strategy

### 1. Data Retention Policy

| Interval | Retention Period | Storage Size | Use Case |
|----------|------------------|--------------|-----------|
| 1 minute | 90 days | ~2GB | Intraday strategies |
| 5 minute | 1 year | ~500MB | Short-term analysis |
| 15 minute | 3 years | ~200MB | Medium-term trends |
| Daily | 10 years | ~50MB | Long-term backtesting |

### 2. Fetching Strategy

**Batch Processing**:
- Process 10 contracts at a time
- 200ms delay between API calls
- 2-second pause between batches
- Maximum 5 calls per second

**Error Recovery**:
- Retry failed requests with exponential backoff
- Skip problematic instruments
- Continue processing remaining contracts
- Log all errors for investigation

### 3. Data Sources Priority

1. **Primary**: Kite Connect API historical endpoint
2. **Backup**: Daily CSV dump for validation
3. **Fallback**: Manual data correction if needed

## 🎯 Contract Tracking Implementation

### 1. Real-time Contract Monitoring

```bash
# Check contract status
cargo run --bin data_manager contracts current
cargo run --bin data_manager contracts expiring --days 7
cargo run --bin data_manager contracts rollover
```

### 2. Contract Lifecycle Management

**Phases**:
1. **New Contract**: Listed but low volume
2. **Active Trading**: High volume, primary contract
3. **Rollover Period**: Volume migrating to next month
4. **Expiry**: Final trading day, position closing

### 3. Rollover Strategy

**Timing**:
- **Monitor**: 15 days before expiry
- **Alert**: 7 days before expiry  
- **Action**: 3 days before expiry
- **Close**: Day before expiry

## 📈 Performance Optimization

### 1. API Rate Limiting

**Limits**:
- Historical data: 3 requests/second
- Instruments: Once per day
- Quotes: 500 instruments per request
- WebSocket: 3000 instruments max

**Implementation**:
```rust
// Rate limiting with configurable delays
pub struct SyncConfig {
    pub rate_limit_delay_ms: u64, // 200ms = 5 calls/second
    pub batch_size: usize,        // 10 contracts per batch
    pub batch_delay_seconds: u64, // 2 seconds between batches
}
```

### 2. Memory Management

**Strategies**:
- Stream processing for large datasets
- Batch database inserts
- Memory-mapped files for daily CSV
- Garbage collection between batches

### 3. Caching Strategy

**Cache Layers**:
- **L1**: In-memory contract data (RAM)
- **L2**: Redis for current prices (Sub-second)
- **L3**: QuestDB for real-time data (Minutes)
- **L4**: TimescaleDB for historical data (Days-Years)

## 🚨 Error Handling & Recovery

### 1. Common Error Scenarios

**Network Issues**:
- Connection timeouts
- Rate limit exceeded
- API server errors

**Data Issues**:
- Missing instruments
- Invalid timestamps
- Corrupt candle data

**Authentication Issues**:
- Token expiration
- Invalid credentials
- API key suspension

### 2. Recovery Strategies

**Automatic Recovery**:
- Retry with exponential backoff
- Skip problematic instruments
- Continue with next batch
- Schedule retry later

**Manual Intervention**:
- Token refresh required
- Data gap filling
- Contract mapping updates
- System maintenance

## 🔧 Monitoring & Alerting

### 1. Health Checks

```bash
# Check sync status
cargo run --bin data_manager sync status

# Verify market timing
cargo run --bin data_manager market status

# Contract statistics
cargo run --bin data_manager contracts stats
```

### 2. Key Metrics

**Data Quality**:
- Sync success rate (target: >95%)
- Data completeness (target: >99%)
- API response time (target: <2s)
- Error rate (target: <1%)

**Contract Tracking**:
- Active contracts count
- Expiring contracts alerts
- Rollover schedule accuracy
- Volume migration tracking

## 🛠 Implementation Commands

### Setup and Configuration

```bash
# Initial setup
cd data
cargo build --release

# Configure sync schedule (cron example for Linux/macOS)
# Daily sync at 8:30 AM IST (3:00 AM UTC)
echo "0 3 * * 1-5 cd /path/to/data && cargo run --bin data_manager sync daily" | crontab -

# Manual sync
cargo run --bin data_manager sync daily
```

### Daily Operations

```bash
# Morning routine (8:30 AM IST)
cargo run --bin data_manager sync daily

# Check contract status
cargo run --bin data_manager contracts current

# Monitor expiring contracts
cargo run --bin data_manager contracts expiring --days 7

# Fetch specific historical data
cargo run --bin data_manager historical fetch --symbol RELIANCE --interval day --days 90
```

### Troubleshooting

```bash
# Check sync status
cargo run --bin data_manager sync status

# Verify market hours
cargo run --bin data_manager market status

# Review contract statistics
cargo run --bin data_manager contracts stats

# Test authentication
cargo run --bin auto_auth run
```

## 📅 Implementation Timeline

### Phase 1: Core Data Management (✅ Complete)
- [x] Automated authentication system
- [x] Instruments fetching and filtering
- [x] Futures contract classification
- [x] Historical data structures
- [x] Daily sync framework

### Phase 2: Database Integration (Next)
- [ ] TimescaleDB schema implementation
- [ ] QuestDB real-time storage
- [ ] Redis caching layer
- [ ] Data pipeline automation

### Phase 3: Advanced Features (Future)
- [ ] WebSocket real-time data
- [ ] Machine learning data prep
- [ ] Strategy backtesting data
- [ ] Portfolio tracking integration

## 🎯 Success Metrics

**Operational Excellence**:
- 100% automated daily updates
- <1% data synchronization errors
- Zero manual intervention required
- Complete contract lifecycle tracking

**Data Quality**:
- 99.9% data completeness
- Real-time contract expiry alerts
- Accurate historical data across all timeframes
- Seamless rollover management

This comprehensive data management strategy ensures reliable, automated, and scalable data operations for the Matrix Mind Trading Agent system.
