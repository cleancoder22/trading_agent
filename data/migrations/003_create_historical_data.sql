-- Migration: Create historical_data table for daily OHLCV data
-- Description: Stores historical candle data from Kite Connect API
-- Date: 2025-07-14

-- Create hypertable for time-series data storage (TimescaleDB)
CREATE TABLE historical_data (
    instrument_token BIGINT NOT NULL,           -- Kite instrument token
    symbol TEXT NOT NULL,                       -- Trading symbol for reference
    exchange TEXT NOT NULL,                     -- Exchange (NSE, BSE, etc.)
    interval TEXT NOT NULL,                     -- Candle interval (day, minute, etc.)
    timestamp TIMESTAMPTZ NOT NULL,             -- Candle timestamp (with timezone)
    open DECIMAL(15,4) NOT NULL,                -- Open price
    high DECIMAL(15,4) NOT NULL,                -- High price
    low DECIMAL(15,4) NOT NULL,                 -- Low price
    close DECIMAL(15,4) NOT NULL,               -- Close price
    volume BIGINT NOT NULL DEFAULT 0,           -- Volume traded
    oi BIGINT DEFAULT NULL,                     -- Open Interest (for F&O)
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    -- Composite primary key including timestamp for TimescaleDB compatibility
    PRIMARY KEY (instrument_token, interval, timestamp)
);

-- Convert to hypertable for time-series optimization (TimescaleDB)
-- This will partition the data by time for better performance
SELECT create_hypertable('historical_data', 'timestamp', 
    chunk_time_interval => INTERVAL '7 days',
    if_not_exists => TRUE);

-- Primary indexes for performance
-- Note: Primary key already provides unique constraint on (instrument_token, interval, timestamp)
CREATE INDEX idx_historical_symbol ON historical_data(symbol);
CREATE INDEX idx_historical_instrument_token ON historical_data(instrument_token);
CREATE INDEX idx_historical_exchange ON historical_data(exchange);
CREATE INDEX idx_historical_interval ON historical_data(interval);
CREATE INDEX idx_historical_timestamp ON historical_data(timestamp DESC);

-- Composite indexes for common query patterns
CREATE INDEX idx_historical_token_interval_time ON historical_data(instrument_token, interval, timestamp DESC);
CREATE INDEX idx_historical_symbol_interval_time ON historical_data(symbol, interval, timestamp DESC);

-- Comments for documentation
COMMENT ON TABLE historical_data IS 'Historical OHLCV data from Kite Connect API stored as time-series';
COMMENT ON COLUMN historical_data.instrument_token IS 'Kite Connect instrument token for API calls';
COMMENT ON COLUMN historical_data.symbol IS 'Trading symbol for human reference';
COMMENT ON COLUMN historical_data.interval IS 'Candle interval: day, minute, 3minute, 5minute, 10minute, 15minute, 30minute, 60minute';
COMMENT ON COLUMN historical_data.timestamp IS 'Candle timestamp in IST with timezone info';
COMMENT ON COLUMN historical_data.open IS 'Opening price of the candle';
COMMENT ON COLUMN historical_data.high IS 'Highest price in the candle';
COMMENT ON COLUMN historical_data.low IS 'Lowest price in the candle';
COMMENT ON COLUMN historical_data.close IS 'Closing price of the candle';
COMMENT ON COLUMN historical_data.volume IS 'Volume traded in the candle period';
COMMENT ON COLUMN historical_data.oi IS 'Open Interest at candle close (NULL for cash/equity)';

-- Data retention policy (optional - keep 5 years of daily data)
-- For daily data, we'll keep more history
-- For intraday data, we might want shorter retention
-- SELECT add_retention_policy('historical_data', INTERVAL '5 years', if_not_exists => TRUE);

-- Create a view for daily data specifically
CREATE VIEW daily_historical_data AS
SELECT 
    instrument_token,
    symbol,
    exchange,
    timestamp,
    open,
    high,
    low,
    close,
    volume,
    oi,
    created_at,
    updated_at
FROM historical_data 
WHERE interval = 'day'
ORDER BY timestamp DESC;

COMMENT ON VIEW daily_historical_data IS 'View for daily candle data only';

-- Function to update the updated_at timestamp
CREATE OR REPLACE FUNCTION update_historical_data_timestamp()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = CURRENT_TIMESTAMP;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Trigger to automatically update the updated_at column
CREATE TRIGGER trigger_update_historical_data_timestamp
    BEFORE UPDATE ON historical_data
    FOR EACH ROW
    EXECUTE FUNCTION update_historical_data_timestamp();
