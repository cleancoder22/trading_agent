-- Migration: Create underlying_assets_futures table
-- Description: Master table for all underlying assets that have futures contracts
-- Date: 2025-07-12

CREATE TABLE underlying_assets_futures (
    id SERIAL PRIMARY KEY,
    symbol VARCHAR(20) UNIQUE NOT NULL,           -- e.g., "RELIANCE", "NIFTY"
    name VARCHAR(200) NOT NULL,                   -- e.g., "Reliance Industries Limited"
    exchange VARCHAR(10) NOT NULL,                -- "NSE" or "BSE" from API
    lot_size INTEGER NOT NULL,                    -- Standard lot size
    tick_size DECIMAL(10,4) NOT NULL,             -- Minimum price movement
    is_active BOOLEAN DEFAULT true,               -- Currently trading
    first_listed_date DATE,                       -- When futures started (nullable)
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Indexes for performance
CREATE INDEX idx_underlying_symbol ON underlying_assets_futures(symbol);
CREATE INDEX idx_underlying_active ON underlying_assets_futures(is_active);
CREATE INDEX idx_underlying_exchange ON underlying_assets_futures(exchange);

-- Comments for documentation
COMMENT ON TABLE underlying_assets_futures IS 'Master table for underlying assets that have futures contracts';
COMMENT ON COLUMN underlying_assets_futures.symbol IS 'Short symbol like RELIANCE, NIFTY';
COMMENT ON COLUMN underlying_assets_futures.name IS 'Full company/index name';
COMMENT ON COLUMN underlying_assets_futures.lot_size IS 'Standard futures lot size';
COMMENT ON COLUMN underlying_assets_futures.tick_size IS 'Minimum price movement (e.g., 0.05)';
COMMENT ON COLUMN underlying_assets_futures.first_listed_date IS 'When futures trading started for this underlying';

-- Sample data (commented out - will be populated via Rust)
/*
INSERT INTO underlying_assets_futures (symbol, name, exchange, segment, lot_size, tick_size) VALUES
('RELIANCE', 'Reliance Industries Limited', 'NSE', 'NFO-FUT', 250, 0.05),
('NIFTY', 'NIFTY 50', 'NSE', 'NFO-FUT', 50, 0.05),
('BANKNIFTY', 'NIFTY Bank', 'NSE', 'NFO-FUT', 15, 0.05);
*/
