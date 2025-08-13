# Incremental Historical Data Sync

The **Incremental Historical Data Sync** is a smart data synchronization system that keeps your historical data database up-to-date by fetching only the missing data gaps from the last available date to today.

## 🎯 **Core Functionality**

### **Smart Gap Detection**
- ✅ **Finds last data date** for each asset in the database
- ✅ **Calculates missing days** from last date to today (inclusive)
- ✅ **Skips up-to-date assets** automatically
- ✅ **Handles new assets** with initial 30-day data fetch

### **Intelligent Data Fetching**
- ✅ **Chunked requests** for large date ranges (respects 2000-day API limit)
- ✅ **Parallel processing** with configurable concurrency
- ✅ **Rate limiting** to avoid API throttling
- ✅ **Retry logic** with exponential backoff
- ✅ **Conflict resolution** (upsert) for duplicate data

## 🚀 **Usage**

### **Command Line Interface**
```bash
# Basic usage - sync daily data for all assets
cargo run --bin incremental_historical_sync

# With custom settings
cargo run --bin incremental_historical_sync -- \
    --interval day \
    --concurrent 5 \
    --delay 300 \
    --verbose

# Different intervals
cargo run --bin incremental_historical_sync -- --interval 5minute
cargo run --bin incremental_historical_sync -- --interval 15minute

# Conservative settings for slower connections
cargo run --bin incremental_historical_sync -- \
    --concurrent 2 \
    --delay 500
```

### **Cron Job Setup**
```bash
# Daily sync at 4:00 PM IST (after market close)
0 16 * * 1-5 /path/to/trading_agent/scripts/daily_incremental_sync.sh

# Multiple syncs per day
0 12 * * 1-5 /path/to/trading_agent/scripts/daily_incremental_sync.sh  # Lunch break
30 15 * * 1-5 /path/to/trading_agent/scripts/daily_incremental_sync.sh # After market close
```

### **Environment Variables for Cron**
```bash
# Set in crontab or script
export SYNC_INTERVAL="day"        # day, 5minute, 15minute, etc.
export SYNC_CONCURRENT="3"        # Number of parallel assets
export SYNC_DELAY="400"           # Milliseconds between API calls
export SYNC_VERBOSE="false"       # Enable verbose logging
```

## 📊 **Command Line Options**

| Option | Default | Description |
|--------|---------|-------------|
| `--interval` | `day` | Data interval: `minute`, `5minute`, `15minute`, `30minute`, `day` |
| `--concurrent` | `5` | Maximum concurrent assets to process |
| `--delay` | `300` | Delay between API calls in milliseconds |
| `--dry-run` | `false` | Show what would be synced without making changes |
| `--verbose` | `false` | Enable detailed logging |

## 🔄 **Sync Process Flow**

### **1. Asset Discovery**
```
📊 Get all active assets from database
🔍 Check last data date for each asset
📅 Calculate date gaps that need filling
```

### **2. Smart Processing**
```
✅ Assets up-to-date → Skip (logged as "up_to_date")
📈 Assets with gaps → Process (logged as "success") 
❌ API failures → Retry with backoff (logged as "error")
🆕 New assets → Fetch last 30 days (logged as "success")
```

### **3. Efficient Data Fetching**
```
🔗 Chunk large date ranges (max 1900 days per request)
⚡ Process assets in parallel (configurable concurrency)
🛡️ Rate limiting between API calls
🔄 Retry failed requests up to 3 times
💾 Batch insert to database with conflict resolution
```

## 📈 **Example Output**

```
🚀 Starting incremental historical data sync
⚙️ Config: interval=day, max_concurrent=5, api_delay=300ms
📊 Found 232 active assets to sync
🔍 Checking last data dates for all assets...
🔍 Found existing data for 231/232 assets

🔄 RELIANCE: Syncing 1 days from 2025-07-18 to 2025-07-18
✅ RELIANCE: Sync completed - 1 candles fetched, 1 stored

📊 Final Statistics:
   📁 Total Assets: 232
   ✅ Assets with Gaps Filled: 45
   📅 Assets Up-to-Date: 187
   📈 Total Candles Fetched: 45
   💾 Total Candles Stored: 45
   ⏱️ Duration: 12.34 seconds

🎉 Incremental sync completed successfully!
```

## 🛡️ **Error Handling**

### **Common Scenarios**
- **Invalid Token** → Prompts to run `cargo run --bin auto_auth run`
- **API Rate Limiting** → Automatic delays and retry logic
- **Network Timeouts** → Exponential backoff with 3 retry attempts
- **Database Conflicts** → Upsert logic handles duplicates gracefully
- **Missing Assets** → New assets get initial 30-day data fetch

### **Monitoring & Alerts**
```bash
# Check last sync status
grep "Final Statistics" /path/to/logs/incremental_sync_*.log | tail -1

# Count recent errors
grep "ERROR" /path/to/logs/incremental_sync_$(date +%Y%m%d)*.log | wc -l

# Get sync summary
docker exec matrix_mind_timescaledb psql -U matrix_user -d matrix_mind -c "
SELECT COUNT(*) as total_records, 
       COUNT(DISTINCT instrument_token) as unique_assets,
       MAX(timestamp)::date as latest_date
FROM historical_data WHERE interval = 'day';"
```

## ⚙️ **Configuration Tuning**

### **Performance Settings**
```bash
# High-speed connection (aggressive)
--concurrent 8 --delay 200

# Standard connection (balanced)  
--concurrent 5 --delay 300

# Slow connection (conservative)
--concurrent 2 --delay 500

# Very slow connection (safe)
--concurrent 1 --delay 1000
```

### **Market Hours Optimization**
```bash
# During market hours (9:15 AM - 3:30 PM IST)
--concurrent 2 --delay 500  # Be gentle with API

# After market hours (3:30 PM - 9:15 AM IST)
--concurrent 8 --delay 200  # Can be more aggressive
```

## 🔗 **Integration with Other Tools**

### **Combine with Bulk Fetcher**
```bash
# Initial setup: Fetch 25 years of data
cargo run --bin bulk_fetch_historical

# Daily maintenance: Fill gaps incrementally  
cargo run --bin incremental_historical_sync
```

### **Combine with Data Manager**
```bash
# Daily comprehensive sync (includes instruments + historical)
cargo run --bin data_manager sync daily

# Or just historical gaps
cargo run --bin incremental_historical_sync
```

## 📅 **Scheduling Recommendations**

### **Production Schedule**
```bash
# Update underlying assets (7:30 AM IST)
30 7 * * 1-5 cd /path/to/data && cargo run --bin sync_underlying_assets

# Incremental sync during lunch (12:30 PM IST)  
30 12 * * 1-5 cd /path/to/data && cargo run --bin incremental_historical_sync

# Final sync after market close (4:00 PM IST)
0 16 * * 1-5 /path/to/scripts/daily_incremental_sync.sh

# Weekend cleanup (Saturday 2:00 AM IST)
0 2 * * 6 cd /path/to/data && cargo run --bin incremental_historical_sync --verbose
```

### **Development Schedule**
```bash
# Frequent updates during development
*/15 * * * * cd /path/to/data && cargo run --bin incremental_historical_sync --concurrent 2
```

## 🎯 **Best Practices**

1. **Token Management** - Run `auto_auth` before sync jobs
2. **Rate Limiting** - Use conservative settings during market hours
3. **Monitoring** - Check logs regularly for sync health
4. **Database Maintenance** - Monitor TimescaleDB performance
5. **Error Handling** - Set up alerts for failed syncs
6. **Backup Strategy** - Regular database backups before bulk operations

This incremental sync system ensures your historical data stays current with minimal API usage and maximum efficiency! 🚀
