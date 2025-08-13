# Quick Reference Guide

## 🚀 Essential Commands

### Authentication
```bash
# First time setup
cargo run --bin auto_auth run

# Check if authenticated
cargo run --bin auto_auth status

# Force re-authentication
cargo run --bin auto_auth run
```

### Data Fetching
```bash
# List futures (first 20 stocks)
cargo run --bin fo_instruments list

# All stocks with full details
cargo run --bin fo_instruments detailed

# Market statistics
cargo run --bin fo_instruments stats

# With debug logging
RUST_LOG=debug cargo run --bin fo_instruments list
```

## 📊 Key Numbers

- **Total Futures Stocks**: 231
- **Total Futures Contracts**: 672
- **Major Indices**: NIFTY, BANKNIFTY, FINNIFTY, SENSEX
- **Contract Types**: Current, Next, Far month expiries
- **Data Size**: 7MB CSV download, ~50MB memory usage

## 🔧 File Locations

- **Config**: `/Users/roshank/Desktop/poc/trading_agent/.env`
- **Source**: `/Users/roshank/Desktop/poc/trading_agent/data/src/`
- **Binaries**: `auto_auth.rs`, `fo_instruments.rs`
- **Core Logic**: `kite/instruments.rs`, `kite/auth.rs`

## 🏷️ Key Data Fields

### FoStock
```rust
underlying_symbol: "RELIANCE"     // Stock symbol
name: "RELIANCE INDUSTRIES LTD"   // Full name  
futures_count: 3                  // Number of contracts
lot_size: 250                     // Minimum quantity
available_expiries: ["Jul", "Aug", "Sep"]  // Contract months
```

### Instrument
```rust
tradingsymbol: "RELIANCE25JULFUT" // Full contract name
instrument_type: "FUT"            // Contract type
segment: "NFO-FUT"               // Exchange segment
expiry: "2025-07-31"             // Expiry date
```

## 🚨 Common Issues

| Problem | Quick Fix |
|---------|-----------|
| No access token | `cargo run --bin auto_auth run` |
| Token expired | Re-run auth command |
| Build errors | `cargo clean && cargo build` |
| Network timeout | Check internet connection |
| Wrong data | Verify API credentials |

## 📈 Sample Outputs

### List Command
```
🎯 Futures Stocks (231 stocks)
1. RELIANCE (RELIANCE INDUSTRIES LIMITED)
   📦 Lot Size: 250
   📈 Futures Contracts: 3
   📅 Expiries: 2025-07-31, 2025-08-28, 2025-09-30
```

### Status Command
```
✅ Status: AUTHENTICATED
👤 User: Khadar Mohammed Roshan JE0567
⏰ Token expires in: 12 hours 34 minutes
🔑 API Key: 9tqi***
```

### Stats Command
```
📊 Futures Market Statistics
📈 Instrument Counts:
   Total Futures Contracts: 672
🏢 Underlying Stocks:
   Total Futures Stocks: 231
   Average Lot Size: 1,234
```

## 🔄 Typical Workflow

1. **Morning Setup**: Check auth status
2. **If needed**: Re-authenticate 
3. **Fetch Data**: Get latest futures list
4. **Analysis**: Use data for trading decisions
5. **Evening**: Optional data refresh

## 🛠️ Development Tips

- **Fast compile**: Use `cargo check` for syntax checking
- **Debug mode**: Add `RUST_LOG=debug` for verbose output
- **Clean build**: `cargo clean` if strange errors occur
- **Format code**: `cargo fmt` for consistent styling
- **Run tests**: `cargo test` (when tests are added)

---

*Last updated: July 12, 2025*
