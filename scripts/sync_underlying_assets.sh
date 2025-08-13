#!/bin/bash

# Script to run the underlying assets sync binary
# This script can be used directly or called from cron

set -euo pipefail

# Configuration
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA_DIR="$(dirname "$SCRIPT_DIR")/data"
LOG_DIR="$(dirname "$SCRIPT_DIR")/logs"  # Use local logs directory for development
BINARY_NAME="sync_underlying_assets"

# Ensure log directory exists
mkdir -p "$LOG_DIR"

# Function to log with timestamp
log() {
    echo "[$(date '+%Y-%m-%d %H:%M:%S')] $1" | tee -a "$LOG_DIR/sync.log"
}

# Function to send notification (can be extended for Slack/email)
notify() {
    local status="$1"
    local message="$2"
    
    log "$status: $message"
    
    # Uncomment and configure for email notifications
    # echo "$message" | mail -s "Matrix Mind Sync $status" admin@example.com
    
    # Uncomment and configure for Slack notifications
    # curl -X POST -H 'Content-type: application/json' \
    #   --data "{\"text\":\"Matrix Mind Sync $status: $message\"}" \
    #   YOUR_SLACK_WEBHOOK_URL
}

# Parse command line arguments
MODE="daily"
VERBOSE=false

while [[ $# -gt 0 ]]; do
    case $1 in
        --mode)
            MODE="$2"
            shift 2
            ;;
        --verbose|-v)
            VERBOSE=true
            shift
            ;;
        --help|-h)
            echo "Usage: $0 [--mode daily|cleanup|dry-run] [--verbose]"
            echo ""
            echo "Options:"
            echo "  --mode     Sync mode: daily, cleanup, or dry-run (default: daily)"
            echo "  --verbose  Enable verbose logging"
            echo "  --help     Show this help message"
            exit 0
            ;;
        *)
            echo "Unknown option: $1"
            echo "Use --help for usage information"
            exit 1
            ;;
    esac
done

log "Starting underlying assets sync (mode: $MODE)"

# Change to data directory
cd "$DATA_DIR"

# Set environment variables
export PATH="$HOME/.cargo/bin:$PATH"  # Ensure Rust/Cargo is in PATH
export RUST_LOG="${RUST_LOG:-info}"
if [ "$VERBOSE" = true ]; then
    export RUST_LOG="debug"
fi

# Build the binary if it doesn't exist or is outdated
if [ ! -f "target/release/$BINARY_NAME" ] || [ "src/bin/${BINARY_NAME}.rs" -nt "target/release/$BINARY_NAME" ]; then
    log "Building sync binary..."
    if ! cargo build --release --bin "$BINARY_NAME" >> "$LOG_DIR/build.log" 2>&1; then
        notify "BUILD_FAILED" "Failed to build sync binary. Check $LOG_DIR/build.log for details."
        exit 1
    fi
    log "Build completed successfully"
fi

# Run the sync
log "Executing sync with mode: $MODE"
START_TIME=$(date +%s)

# Run the binary and capture output
if "./target/release/$BINARY_NAME" --mode "$MODE" $([ "$VERBOSE" = true ] && echo "--verbose") >> "$LOG_DIR/sync.log" 2>&1; then
    END_TIME=$(date +%s)
    DURATION=$((END_TIME - START_TIME))
    notify "SUCCESS" "Sync completed successfully in ${DURATION}s (mode: $MODE)"
    exit 0
else
    END_TIME=$(date +%s)
    DURATION=$((END_TIME - START_TIME))
    notify "FAILED" "Sync failed after ${DURATION}s (mode: $MODE). Check $LOG_DIR/sync.log for details."
    exit 1
fi
