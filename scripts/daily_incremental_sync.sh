#!/bin/bash

# Daily Incremental Historical Data Sync
# Fills gaps from last data date to today for all assets

# Set script directory and configuration
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TRADING_AGENT_DIR="$(dirname "$SCRIPT_DIR")"
DATA_DIR="$TRADING_AGENT_DIR/data"
LOGS_DIR="$TRADING_AGENT_DIR/logs"

# Create logs directory if it doesn't exist
mkdir -p "$LOGS_DIR"

# Set up logging
TIMESTAMP=$(date +"%Y%m%d_%H%M%S")
LOG_FILE="$LOGS_DIR/incremental_sync_$TIMESTAMP.log"

# Function to log with timestamp
log() {
    echo "[$(date '+%Y-%m-%d %H:%M:%S')] $1" | tee -a "$LOG_FILE"
}

# Function to handle errors
handle_error() {
    log "ERROR: $1"
    exit 1
}

# Function to check if market is open (optional - only sync during market hours)
is_market_hours() {
    # IST timezone check: Market hours 9:15 AM - 3:30 PM on weekdays
    current_hour=$(TZ='Asia/Kolkata' date +%H)
    current_minute=$(TZ='Asia/Kolkata' date +%M)
    day_of_week=$(date +%u) # 1=Monday, 7=Sunday
    
    # Skip weekends
    if [[ $day_of_week -gt 5 ]]; then
        return 1
    fi
    
    # Check if within market hours (9:15 AM to 3:30 PM IST)
    if [[ $current_hour -lt 9 ]] || [[ $current_hour -gt 15 ]]; then
        return 1
    fi
    
    if [[ $current_hour -eq 9 && $current_minute -lt 15 ]]; then
        return 1
    fi
    
    if [[ $current_hour -eq 15 && $current_minute -gt 30 ]]; then
        return 1
    fi
    
    return 0
}

# Main execution
log "🚀 Starting Daily Incremental Historical Data Sync"
log "📁 Working Directory: $DATA_DIR"
log "📝 Log File: $LOG_FILE"

# Change to data directory
cd "$DATA_DIR" || handle_error "Failed to change to data directory: $DATA_DIR"

# Check if we're in trading hours (optional - remove this check if you want 24/7 sync)
# if ! is_market_hours; then
#     log "⏰ Market is closed - scheduling sync for market hours"
#     exit 0
# fi

# Configuration
INTERVAL="${SYNC_INTERVAL:-day}"
CONCURRENT="${SYNC_CONCURRENT:-3}"
DELAY="${SYNC_DELAY:-400}"
VERBOSE="${SYNC_VERBOSE:-false}"

log "⚙️ Configuration:"
log "   Interval: $INTERVAL"
log "   Concurrent Assets: $CONCURRENT"
log "   API Delay: ${DELAY}ms"
log "   Verbose: $VERBOSE"

# Build the command
CMD_ARGS="--interval $INTERVAL --concurrent $CONCURRENT --delay $DELAY"
if [[ "$VERBOSE" == "true" ]]; then
    CMD_ARGS="$CMD_ARGS --verbose"
fi

log "🔄 Executing incremental sync..."
log "📋 Command: cargo run --bin incremental_historical_sync -- $CMD_ARGS"

# Execute the sync
if [[ "$VERBOSE" == "true" ]]; then
    cargo run --bin incremental_historical_sync -- $CMD_ARGS 2>&1 | tee -a "$LOG_FILE"
    SYNC_EXIT_CODE=${PIPESTATUS[0]}
else
    cargo run --bin incremental_historical_sync -- $CMD_ARGS >> "$LOG_FILE" 2>&1
    SYNC_EXIT_CODE=$?
fi

# Check results
if [[ $SYNC_EXIT_CODE -eq 0 ]]; then
    log "✅ Incremental sync completed successfully"
    
    # Get quick stats
    log "📊 Checking database statistics..."
    STATS=$(docker exec matrix_mind_timescaledb psql -U matrix_user -d matrix_mind -t -c "
        SELECT 
            COUNT(*) as total_records,
            COUNT(DISTINCT instrument_token) as unique_assets,
            MAX(timestamp)::date as latest_date
        FROM historical_data 
        WHERE interval = '$INTERVAL';" 2>/dev/null)
    
    if [[ $? -eq 0 ]]; then
        log "📈 Database Stats: $STATS"
    fi
    
    # Cleanup old logs (keep last 7 days)
    find "$LOGS_DIR" -name "incremental_sync_*.log" -mtime +7 -delete 2>/dev/null
    
    log "🎉 Daily incremental sync completed successfully!"
    exit 0
else
    log "❌ Incremental sync failed with exit code: $SYNC_EXIT_CODE"
    log "🔍 Check the log file for details: $LOG_FILE"
    
    # Send alert (optional - uncomment and configure)
    # echo "Historical data sync failed at $(date)" | mail -s "Trading Alert: Sync Failed" admin@example.com
    
    exit $SYNC_EXIT_CODE
fi
