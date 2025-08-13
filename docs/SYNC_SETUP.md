# Underlying Assets Sync - Setup and Usage Guide

## Overview

The `sync_underlying_assets` binary provides automated synchronization of underlying assets for F&O trading from the Kite Connect API. It handles banned/obsolete instruments using a soft-delete approach and provides comprehensive logging and monitoring.

## Features

- **Daily Sync**: Full refresh of underlying assets with soft deletes
- **Cleanup Mode**: Weekly cleanup of long-inactive assets
- **Dry Run Mode**: Test mode without database changes
- **Robust Error Handling**: Retry mechanisms and comprehensive logging
- **Monitoring**: Detailed sync reports and statistics
- **Cron-ready**: Designed to run as scheduled jobs

## Binary Modes

### Daily Mode (Default)
```bash
./scripts/sync_underlying_assets.sh --mode daily
```
- Fetches latest F&O instruments from Kite API
- Marks all current assets as inactive (soft delete)
- Upserts active underlying assets from latest data
- Logs obsolete/deactivated assets
- **Recommended Schedule**: Daily at 8:45 AM IST

### Cleanup Mode
```bash
./scripts/sync_underlying_assets.sh --mode cleanup
```
- Identifies long-inactive assets (>30 days)
- Performs maintenance cleanup
- **Recommended Schedule**: Weekly on Sundays

### Dry Run Mode
```bash
./scripts/sync_underlying_assets.sh --mode dry-run
```
- Tests sync without making database changes
- Useful for debugging and validation

## Installation and Setup

### 1. Build the Binary

```bash
cd data
cargo build --release --bin sync_underlying_assets
```

### 2. Set Up Environment

Ensure your environment configuration is set up:

```bash
# Copy and configure environment file
cp config/env.template config/.env

# Edit with your Kite API credentials and database URL
vim config/.env
```

Required environment variables:
- `KITE_API_KEY`: Your Kite Connect API key
- `KITE_API_SECRET`: Your Kite Connect API secret
- `DATABASE_URL`: PostgreSQL connection string

### 3. Test the Binary

```bash
# Test with dry run
./scripts/sync_underlying_assets.sh --mode dry-run --verbose

# Test actual sync (be careful in production)
./scripts/sync_underlying_assets.sh --mode daily --verbose
```

## Cron Job Setup

### Daily Sync Schedule

Add to your crontab (`crontab -e`):

```bash
# Daily sync at 8:45 AM IST (after market opens and instruments are updated)
45 8 * * * /path/to/trading_agent/scripts/sync_underlying_assets.sh --mode daily

# Weekly cleanup on Sunday at 9:00 AM IST
0 9 * * 0 /path/to/trading_agent/scripts/sync_underlying_assets.sh --mode cleanup
```

### Production Cron Setup

For production environments with monitoring:

```bash
# Daily sync with failure notifications
45 8 * * * /path/to/trading_agent/scripts/sync_underlying_assets.sh --mode daily || echo "Sync failed" | mail -s "Matrix Mind Sync Failed" admin@company.com

# Weekly cleanup
0 9 * * 0 /path/to/trading_agent/scripts/sync_underlying_assets.sh --mode cleanup

# Monthly full rebuild (optional - for data integrity)
0 2 1 * * /path/to/trading_agent/scripts/sync_underlying_assets.sh --mode daily --verbose
```

### Alternative Scheduling Options

#### Using systemd (Linux)

Create service file `/etc/systemd/system/matrix-mind-sync.service`:

```ini
[Unit]
Description=Matrix Mind Underlying Assets Sync
After=network.target

[Service]
Type=oneshot
User=trading
WorkingDirectory=/path/to/trading_agent
ExecStart=/path/to/trading_agent/scripts/sync_underlying_assets.sh --mode daily
StandardOutput=journal
StandardError=journal
```

Create timer file `/etc/systemd/system/matrix-mind-sync.timer`:

```ini
[Unit]
Description=Matrix Mind Daily Sync Timer
Requires=matrix-mind-sync.service

[Timer]
OnCalendar=*-*-* 08:45:00
Persistent=true

[Install]
WantedBy=timers.target
```

Enable and start:
```bash
sudo systemctl enable matrix-mind-sync.timer
sudo systemctl start matrix-mind-sync.timer
```

## Monitoring and Logging

### Log Files

- **Sync Logs**: `/var/log/matrix_mind/sync.log`
- **Build Logs**: `/var/log/matrix_mind/build.log`

### Log Rotation

Set up logrotate (`/etc/logrotate.d/matrix-mind`):

```
/var/log/matrix_mind/*.log {
    daily
    rotate 30
    compress
    delaycompress
    missingok
    notifempty
    create 644 trading trading
}
```

### Monitoring Commands

```bash
# Check sync status
tail -f /var/log/matrix_mind/sync.log

# View recent sync reports
grep "Sync completed" /var/log/matrix_mind/sync.log | tail -5

# Check for errors
grep "ERROR\|FAILED" /var/log/matrix_mind/sync.log | tail -10

# Monitor active/inactive assets
psql -d your_db -c "SELECT COUNT(*) as total, COUNT(CASE WHEN is_active THEN 1 END) as active FROM underlying_assets_futures;"
```

## Database Schema

The sync process works with the `underlying_assets_futures` table:

```sql
-- View current state
SELECT 
    COUNT(*) as total_assets,
    COUNT(CASE WHEN is_active = true THEN 1 END) as active_assets,
    COUNT(CASE WHEN is_active = false THEN 1 END) as inactive_assets,
    MAX(updated_at) as last_sync
FROM underlying_assets_futures;

-- View recently deactivated assets
SELECT symbol, name, updated_at 
FROM underlying_assets_futures 
WHERE is_active = false 
ORDER BY updated_at DESC 
LIMIT 10;

-- Asset type breakdown
SELECT asset_type, COUNT(*) as count
FROM underlying_assets_futures 
WHERE is_active = true
GROUP BY asset_type;
```

## Error Handling

### Common Issues and Solutions

1. **Kite API Authentication Failed**
   - Check API credentials in environment file
   - Verify access token is valid
   - Run authentication binary first: `cargo run --bin smart_auth`

2. **Database Connection Failed**
   - Verify DATABASE_URL is correct
   - Check PostgreSQL service is running
   - Verify network connectivity

3. **Sync Timeout**
   - Check network connectivity to Kite API
   - Verify API rate limits aren't exceeded
   - Consider running with `--verbose` for debugging

4. **Partial Sync Failures**
   - Check individual asset errors in logs
   - Verify instrument data format hasn't changed
   - Run dry-run mode to test without changes

### Recovery Procedures

```bash
# Re-run failed sync
./scripts/sync_underlying_assets.sh --mode daily --verbose

# Reset all assets to inactive and re-sync
psql -d your_db -c "UPDATE underlying_assets_futures SET is_active = false;"
./scripts/sync_underlying_assets.sh --mode daily

# Full rebuild (if needed)
psql -d your_db -c "TRUNCATE underlying_assets_futures RESTART IDENTITY;"
./scripts/sync_underlying_assets.sh --mode daily
```

## Performance Considerations

- **Sync Duration**: Typically 30-60 seconds for ~2000 F&O instruments
- **Database Load**: Minimal impact with proper indexing
- **API Calls**: ~5-10 API calls per sync (respects rate limits)
- **Memory Usage**: <100MB during sync process

## Notifications Setup

### Email Notifications

Configure in the sync script:

```bash
# Uncomment and configure in sync_underlying_assets.sh
echo "$message" | mail -s "Matrix Mind Sync $status" admin@example.com
```

### Slack Notifications

```bash
# Uncomment and configure webhook URL in sync_underlying_assets.sh
curl -X POST -H 'Content-type: application/json' \
  --data "{\"text\":\"Matrix Mind Sync $status: $message\"}" \
  YOUR_SLACK_WEBHOOK_URL
```

### Custom Monitoring

Integrate with your monitoring system by parsing the JSON sync reports:

```bash
# Extract sync statistics
./target/release/sync_underlying_assets --mode daily | grep "Sync completed successfully" | jq '.new_assets'
```

## Security Considerations

- Store API credentials securely (environment variables, not code)
- Restrict file permissions on configuration files (`chmod 600`)
- Use dedicated database user with minimal required permissions
- Rotate API credentials regularly
- Monitor for unusual sync patterns or failures

## Troubleshooting

### Debug Mode

Run with maximum verbosity:

```bash
RUST_LOG=debug ./scripts/sync_underlying_assets.sh --mode dry-run --verbose
```

### Manual Execution

Run the binary directly for debugging:

```bash
cd data
RUST_LOG=debug ./target/release/sync_underlying_assets --mode dry-run --verbose
```

### Database Debugging

```sql
-- Check for data consistency issues
SELECT symbol, COUNT(*) 
FROM underlying_assets_futures 
GROUP BY symbol 
HAVING COUNT(*) > 1;

-- Verify recent updates
SELECT symbol, name, is_active, updated_at
FROM underlying_assets_futures 
ORDER BY updated_at DESC 
LIMIT 20;
```
