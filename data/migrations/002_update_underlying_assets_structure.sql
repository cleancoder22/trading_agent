-- Migration: Update underlying_assets_futures table structure
-- Description: Remove first_listed_date, add asset_type, instrument_token, exchange_token
-- Date: 2025-07-14

-- First, create the new table with updated structure
CREATE TABLE underlying_assets_futures_new (
    id SERIAL PRIMARY KEY,
    symbol VARCHAR(20) UNIQUE NOT NULL,           -- e.g., "RELIANCE", "NIFTY"
    name VARCHAR(200) NOT NULL,                   -- e.g., "Reliance Industries Limited", "NIFTY"
    asset_type VARCHAR(10) NOT NULL,              -- "EQUITY" or "INDEX"
    instrument_token BIGINT NOT NULL,             -- Kite instrument token for current month futures
    exchange_token BIGINT NOT NULL,               -- Kite exchange token
    exchange VARCHAR(10) NOT NULL,                -- "NSE" or "BSE" from API
    lot_size INTEGER NOT NULL,                    -- Standard lot size
    tick_size DECIMAL(10,4) NOT NULL,             -- Minimum price movement
    is_active BOOLEAN DEFAULT true,               -- Currently trading
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Copy existing data if any (with default values for new columns)
INSERT INTO underlying_assets_futures_new (
    symbol, name, asset_type, instrument_token, exchange_token, exchange, lot_size, tick_size, is_active, created_at, updated_at
)
SELECT 
    symbol, 
    name, 
    CASE 
        WHEN symbol IN ('NIFTY', 'BANKNIFTY', 'FINNIFTY', 'MIDCPNIFTY', 'SENSEX', 'BANKEX') THEN 'INDEX'
        ELSE 'EQUITY'
    END as asset_type,
    0 as instrument_token,  -- Placeholder, will be updated by populate script
    0 as exchange_token,    -- Placeholder, will be updated by populate script
    exchange, 
    lot_size, 
    tick_size, 
    is_active, 
    created_at, 
    updated_at
FROM underlying_assets_futures;

-- Drop the old table
DROP TABLE underlying_assets_futures;

-- Rename the new table
ALTER TABLE underlying_assets_futures_new RENAME TO underlying_assets_futures;

-- Create indexes for performance
CREATE INDEX idx_underlying_symbol ON underlying_assets_futures(symbol);
CREATE INDEX idx_underlying_active ON underlying_assets_futures(is_active);
CREATE INDEX idx_underlying_exchange ON underlying_assets_futures(exchange);
CREATE INDEX idx_underlying_asset_type ON underlying_assets_futures(asset_type);
CREATE INDEX idx_underlying_instrument_token ON underlying_assets_futures(instrument_token);

-- Comments for documentation
COMMENT ON TABLE underlying_assets_futures IS 'Master table for underlying assets that have futures contracts';
COMMENT ON COLUMN underlying_assets_futures.symbol IS 'Short symbol like RELIANCE, NIFTY';
COMMENT ON COLUMN underlying_assets_futures.name IS 'Full company/index name';
COMMENT ON COLUMN underlying_assets_futures.asset_type IS 'EQUITY for stocks, INDEX for indices';
COMMENT ON COLUMN underlying_assets_futures.instrument_token IS 'Kite instrument token for current month futures';
COMMENT ON COLUMN underlying_assets_futures.exchange_token IS 'Kite exchange token';
COMMENT ON COLUMN underlying_assets_futures.lot_size IS 'Standard futures lot size';
COMMENT ON COLUMN underlying_assets_futures.tick_size IS 'Minimum price movement (e.g., 0.05)';

-- Sample data (commented out - will be populated via Rust)
/*
INSERT INTO underlying_assets_futures (
    symbol, name, asset_type, instrument_token, exchange_token, exchange, lot_size, tick_size
) VALUES
('RELIANCE', 'Reliance Industries Limited', 'EQUITY', 256265, 1000, 'NSE', 250, 0.05),
('NIFTY', 'NIFTY 50', 'INDEX', 13623298, 53216, 'NSE', 50, 0.05),
('BANKNIFTY', 'NIFTY Bank', 'INDEX', 16410370, 64103, 'NSE', 15, 0.05);
*/
