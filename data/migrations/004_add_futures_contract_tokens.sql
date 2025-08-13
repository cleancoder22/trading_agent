-- Migration: Add futures contract instrument tokens for current, next, and far month
-- Description: Add separate columns for tracking instrument tokens of different month contracts
-- Date: 2025-07-18
-- Migration ID: 004

-- Add new columns for futures contract tokens
ALTER TABLE underlying_assets_futures 
ADD COLUMN current_month_token BIGINT DEFAULT NULL,
ADD COLUMN next_month_token BIGINT DEFAULT NULL,
ADD COLUMN far_month_token BIGINT DEFAULT NULL;

-- Migrate existing instrument_token data to current_month_token
UPDATE underlying_assets_futures 
SET current_month_token = instrument_token 
WHERE instrument_token IS NOT NULL AND instrument_token > 0;

-- Add indexes for performance on new token columns
CREATE INDEX idx_underlying_current_token ON underlying_assets_futures(current_month_token);
CREATE INDEX idx_underlying_next_token ON underlying_assets_futures(next_month_token);
CREATE INDEX idx_underlying_far_token ON underlying_assets_futures(far_month_token);

-- Add comments for documentation
COMMENT ON COLUMN underlying_assets_futures.current_month_token IS 'Kite instrument token for current month futures contract';
COMMENT ON COLUMN underlying_assets_futures.next_month_token IS 'Kite instrument token for next month futures contract';
COMMENT ON COLUMN underlying_assets_futures.far_month_token IS 'Kite instrument token for far month futures contract';

-- Optional: We can keep the original instrument_token column for backward compatibility
-- or deprecate it in favor of the specific month tokens
COMMENT ON COLUMN underlying_assets_futures.instrument_token IS 'Underlying asset instrument token (for the stock/index itself). NOT deprecated - this is different from futures contract tokens.';

-- Add constraint to ensure at least one token is present for active assets
-- ALTER TABLE underlying_assets_futures 
-- ADD CONSTRAINT chk_active_has_token 
-- CHECK (
--     is_active = false OR 
--     current_month_token IS NOT NULL OR 
--     next_month_token IS NOT NULL OR 
--     far_month_token IS NOT NULL
-- );

-- Note: The constraint is commented out initially to allow gradual population of tokens
-- Uncomment after populating the new token columns via Rust scripts
