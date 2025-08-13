use anyhow::Result;
use chrono::{DateTime, Utc, NaiveDateTime};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};

/// Underlying asset that has futures contracts
#[derive(Debug, Serialize, Deserialize, Clone, FromRow)]
pub struct UnderlyingAsset {
    pub id: i32,
    pub symbol: String,
    pub name: String,
    pub asset_type: String,             // "EQUITY" or "INDEX"
    pub instrument_token: i64,          // Underlying asset's instrument token (for the stock/index itself)
    pub exchange_token: i64,            // Kite exchange token
    pub exchange: String,
    pub lot_size: i32,
    pub tick_size: rust_decimal::Decimal,
    pub is_active: Option<bool>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    // Futures contract tokens for different months
    pub current_month_token: Option<i64>,   // Current month futures contract
    pub next_month_token: Option<i64>,      // Next month futures contract
    pub far_month_token: Option<i64>,       // Far month futures contract
}

/// Create request for new underlying asset
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CreateUnderlyingAsset {
    pub symbol: String,
    pub name: String,
    pub asset_type: String,             // "EQUITY" or "INDEX"
    pub instrument_token: i64,          // Underlying asset's instrument token (for the stock/index itself)
    pub exchange_token: i64,            // Kite exchange token
    pub exchange: String,
    pub lot_size: i32,
    pub tick_size: rust_decimal::Decimal,
    pub is_active: bool,
    // Futures contract tokens for different months
    pub current_month_token: Option<i64>,   // Current month futures contract
    pub next_month_token: Option<i64>,      // Next month futures contract
    pub far_month_token: Option<i64>,       // Far month futures contract
}

/// Update request for underlying asset
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UpdateUnderlyingAsset {
    pub name: Option<String>,
    pub asset_type: Option<String>,
    pub instrument_token: Option<i64>,          // Underlying asset's instrument token (for the stock/index itself)
    pub exchange_token: Option<i64>,
    pub lot_size: Option<i32>,
    pub tick_size: Option<rust_decimal::Decimal>,
    pub is_active: Option<bool>,
    // Futures contract tokens for different months
    pub current_month_token: Option<i64>,       // Current month futures contract
    pub next_month_token: Option<i64>,          // Next month futures contract
    pub far_month_token: Option<i64>,           // Far month futures contract
}

/// Repository for underlying asset operations
#[derive(Debug, Clone)]
pub struct UnderlyingAssetRepository {
    pool: PgPool,
}

impl UnderlyingAssetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Create a new underlying asset
    pub async fn create(&self, asset: CreateUnderlyingAsset) -> Result<UnderlyingAsset> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            INSERT INTO underlying_assets_futures 
            (symbol, name, asset_type, instrument_token, exchange_token, exchange, lot_size, tick_size, is_active,
             current_month_token, next_month_token, far_month_token)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            RETURNING id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                      lot_size, tick_size, is_active, created_at, updated_at,
                      current_month_token, next_month_token, far_month_token
            "#
        )
        .bind(&asset.symbol)
        .bind(&asset.name)
        .bind(&asset.asset_type)
        .bind(asset.instrument_token)
        .bind(asset.exchange_token)
        .bind(&asset.exchange)
        .bind(asset.lot_size)
        .bind(asset.tick_size)
        .bind(asset.is_active)
        .bind(asset.current_month_token)
        .bind(asset.next_month_token)
        .bind(asset.far_month_token)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Get asset by symbol
    pub async fn get_by_symbol(&self, symbol: &str) -> Result<Option<UnderlyingAsset>> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE symbol = $1
            "#
        )
        .bind(symbol)
        .fetch_optional(&self.pool)
        .await?;

        Ok(record)
    }

    /// Get all active assets
    pub async fn get_active(&self) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE is_active = true
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get all assets (active and inactive)
    pub async fn get_all(&self) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get all assets that have at least one futures contract token
    pub async fn get_all_with_futures_tokens(&self) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE is_active = true 
              AND (current_month_token IS NOT NULL 
                   OR next_month_token IS NOT NULL 
                   OR far_month_token IS NOT NULL)
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get assets by exchange
    pub async fn get_by_exchange(&self, exchange: &str) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at
            FROM underlying_assets_futures
            WHERE exchange = $1 AND is_active = true
            ORDER BY symbol
            "#
        )
        .bind(exchange)
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get underlying assets by asset type
    pub async fn get_by_asset_type(&self, asset_type: &str) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at
            FROM underlying_assets_futures
            WHERE asset_type = $1 AND is_active = true
            ORDER BY symbol
            "#
        )
        .bind(asset_type)
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Update an existing underlying asset
    pub async fn update(&self, symbol: &str, update: UpdateUnderlyingAsset) -> Result<UnderlyingAsset> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            UPDATE underlying_assets_futures 
            SET 
                name = COALESCE($2, name),
                asset_type = COALESCE($3, asset_type),
                instrument_token = COALESCE($4, instrument_token),
                exchange_token = COALESCE($5, exchange_token),
                lot_size = COALESCE($6, lot_size),
                tick_size = COALESCE($7, tick_size),
                is_active = COALESCE($8, is_active),
                current_month_token = COALESCE($9, current_month_token),
                next_month_token = COALESCE($10, next_month_token),
                far_month_token = COALESCE($11, far_month_token),
                updated_at = CURRENT_TIMESTAMP
            WHERE symbol = $1
            RETURNING id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                      lot_size, tick_size, is_active, created_at, updated_at,
                      current_month_token, next_month_token, far_month_token
            "#
        )
        .bind(symbol)
        .bind(update.name)
        .bind(update.asset_type)
        .bind(update.instrument_token)
        .bind(update.exchange_token)
        .bind(update.lot_size)
        .bind(update.tick_size)
        .bind(update.is_active)
        .bind(update.current_month_token)
        .bind(update.next_month_token)
        .bind(update.far_month_token)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Upsert (insert or update) an underlying asset
    pub async fn upsert(&self, asset: CreateUnderlyingAsset) -> Result<UnderlyingAsset> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            INSERT INTO underlying_assets_futures 
                (symbol, name, asset_type, instrument_token, exchange_token, exchange, lot_size, tick_size, is_active,
                 current_month_token, next_month_token, far_month_token)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (symbol) 
            DO UPDATE SET
                name = EXCLUDED.name,
                asset_type = EXCLUDED.asset_type,
                instrument_token = EXCLUDED.instrument_token,
                exchange_token = EXCLUDED.exchange_token,
                exchange = EXCLUDED.exchange,
                lot_size = EXCLUDED.lot_size,
                tick_size = EXCLUDED.tick_size,
                is_active = EXCLUDED.is_active,
                current_month_token = EXCLUDED.current_month_token,
                next_month_token = EXCLUDED.next_month_token,
                far_month_token = EXCLUDED.far_month_token,
                updated_at = CURRENT_TIMESTAMP
            RETURNING id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                      lot_size, tick_size, is_active, created_at, updated_at,
                      current_month_token, next_month_token, far_month_token
            "#
        )
        .bind(&asset.symbol)
        .bind(&asset.name)
        .bind(&asset.asset_type)
        .bind(asset.instrument_token)
        .bind(asset.exchange_token)
        .bind(&asset.exchange)
        .bind(asset.lot_size)
        .bind(asset.tick_size)
        .bind(asset.is_active)
        .bind(asset.current_month_token)
        .bind(asset.next_month_token)
        .bind(asset.far_month_token)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Deactivate an asset
    pub async fn deactivate(&self, symbol: &str) -> Result<UnderlyingAsset> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            UPDATE underlying_assets_futures 
            SET is_active = false, updated_at = CURRENT_TIMESTAMP
            WHERE symbol = $1
            RETURNING id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                      lot_size, tick_size, is_active, created_at, updated_at,
                      current_month_token, next_month_token, far_month_token
            "#
        )
        .bind(symbol)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Delete an asset (hard delete)
    pub async fn delete(&self, symbol: &str) -> Result<()> {
        sqlx::query(
            r#"
            DELETE FROM underlying_assets_futures 
            WHERE symbol = $1
            "#
        )
        .bind(symbol)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Count active assets
    pub async fn count_active(&self) -> Result<i64> {
        let count: (i64,) = sqlx::query_as(
            r#"
            SELECT COUNT(*) as count
            FROM underlying_assets_futures 
            WHERE is_active = true
            "#
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(count.0)
    }

    /// Count all assets
    pub async fn count_all(&self) -> Result<i64> {
        let count: (i64,) = sqlx::query_as(
            r#"
            SELECT COUNT(*) as count
            FROM underlying_assets_futures
            "#
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(count.0)
    }

    /// Search assets by name or symbol
    pub async fn search(&self, query: &str) -> Result<Vec<UnderlyingAsset>> {
        let search_pattern = format!("%{}%", query.to_uppercase());
        
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE (UPPER(symbol) LIKE $1 OR UPPER(name) LIKE $1) 
              AND is_active = true
            ORDER BY 
                CASE WHEN UPPER(symbol) = UPPER($2) THEN 1 ELSE 2 END,
                symbol
            "#
        )
        .bind(&search_pattern)
        .bind(query)
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Mark all assets as inactive (for sync operations)
    pub async fn mark_all_inactive(&self) -> Result<u64> {
        let result = sqlx::query(
            r#"
            UPDATE underlying_assets_futures 
            SET is_active = false, updated_at = CURRENT_TIMESTAMP
            WHERE is_active = true
            "#
        )
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected())
    }

    /// Get inactive assets for logging/monitoring
    pub async fn get_inactive(&self) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE is_active = false
            ORDER BY updated_at DESC, symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get assets that haven't been updated since a certain date
    pub async fn get_stale_assets(&self, days_old: i32) -> Result<Vec<UnderlyingAsset>> {
        let records = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE updated_at < CURRENT_TIMESTAMP - INTERVAL '%1 days'
            ORDER BY updated_at ASC, symbol
            "#
        )
        .bind(days_old)
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get sync statistics
    pub async fn get_sync_stats(&self) -> Result<(i64, i64, i64)> {
        let stats: (i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT 
                COUNT(*) as total,
                COUNT(CASE WHEN is_active = true THEN 1 END) as active,
                COUNT(CASE WHEN is_active = false THEN 1 END) as inactive
            FROM underlying_assets_futures
            "#
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(stats)
    }

    /// Update futures contract tokens for a specific asset
    pub async fn update_futures_tokens(
        &self, 
        symbol: &str, 
        current_month: Option<i64>,
        next_month: Option<i64>,
        far_month: Option<i64>
    ) -> Result<UnderlyingAsset> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            UPDATE underlying_assets_futures 
            SET 
                current_month_token = COALESCE($2, current_month_token),
                next_month_token = COALESCE($3, next_month_token),
                far_month_token = COALESCE($4, far_month_token),
                updated_at = CURRENT_TIMESTAMP
            WHERE symbol = $1
            RETURNING id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                      lot_size, tick_size, is_active, created_at, updated_at,
                      current_month_token, next_month_token, far_month_token
            "#
        )
        .bind(symbol)
        .bind(current_month)
        .bind(next_month)
        .bind(far_month)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Get asset by any futures contract token (current, next, or far)
    pub async fn get_by_contract_token(&self, token: i64) -> Result<Option<UnderlyingAsset>> {
        let record = sqlx::query_as::<_, UnderlyingAsset>(
            r#"
            SELECT id, symbol, name, asset_type, instrument_token, exchange_token, exchange, 
                   lot_size, tick_size, is_active, created_at, updated_at,
                   current_month_token, next_month_token, far_month_token
            FROM underlying_assets_futures
            WHERE current_month_token = $1 OR next_month_token = $1 OR far_month_token = $1
            "#
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await?;

        Ok(record)
    }

    /// Get all assets with their current month contract tokens (for data fetching)
    pub async fn get_current_month_contracts(&self) -> Result<Vec<(String, i64)>> {
        let records: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT symbol, current_month_token
            FROM underlying_assets_futures
            WHERE is_active = true AND current_month_token IS NOT NULL
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get all assets with their next month contract tokens
    pub async fn get_next_month_contracts(&self) -> Result<Vec<(String, i64)>> {
        let records: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT symbol, next_month_token
            FROM underlying_assets_futures
            WHERE is_active = true AND next_month_token IS NOT NULL
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get all assets with their far month contract tokens
    pub async fn get_far_month_contracts(&self) -> Result<Vec<(String, i64)>> {
        let records: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT symbol, far_month_token
            FROM underlying_assets_futures
            WHERE is_active = true AND far_month_token IS NOT NULL
            ORDER BY symbol
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(records)
    }

    /// Get futures contract statistics (how many assets have tokens populated)
    pub async fn get_futures_token_stats(&self) -> Result<(i64, i64, i64, i64)> {
        let stats: (i64, i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT 
                COUNT(*) as total_active,
                COUNT(current_month_token) as current_populated,
                COUNT(next_month_token) as next_populated,
                COUNT(far_month_token) as far_populated
            FROM underlying_assets_futures
            WHERE is_active = true
            "#
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(stats)
    }
}

/// Historical candle data from Kite Connect API
#[derive(Debug, Serialize, Deserialize, Clone, FromRow)]
pub struct HistoricalData {
    pub instrument_token: i64,
    pub symbol: String,
    pub exchange: String,
    pub interval: String,
    pub timestamp: DateTime<Utc>,
    pub open: rust_decimal::Decimal,
    pub high: rust_decimal::Decimal,
    pub low: rust_decimal::Decimal,
    pub close: rust_decimal::Decimal,
    pub volume: i64,
    pub oi: Option<i64>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// Create request for historical data
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CreateHistoricalData {
    pub instrument_token: i64,
    pub symbol: String,
    pub exchange: String,
    pub interval: String,
    pub timestamp: DateTime<Utc>,
    pub open: rust_decimal::Decimal,
    pub high: rust_decimal::Decimal,
    pub low: rust_decimal::Decimal,
    pub close: rust_decimal::Decimal,
    pub volume: i64,
    pub oi: Option<i64>,
}

/// Batch insert for historical data (more efficient for bulk operations)
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BulkHistoricalData {
    pub data: Vec<CreateHistoricalData>,
}

/// Query parameters for historical data
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct HistoricalDataQuery {
    pub instrument_token: Option<i64>,
    pub symbol: Option<String>,
    pub exchange: Option<String>,
    pub interval: Option<String>,
    pub from_date: Option<DateTime<Utc>>,
    pub to_date: Option<DateTime<Utc>>,
    pub limit: Option<i64>,
}

/// Repository for historical data operations
#[derive(Debug, Clone)]
pub struct HistoricalDataRepository {
    pub pool: PgPool,
}

impl HistoricalDataRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Insert a single historical data record
    pub async fn create(&self, data: &CreateHistoricalData) -> Result<HistoricalData> {
        let record = sqlx::query_as::<_, HistoricalData>(
            r#"
            INSERT INTO historical_data (
                instrument_token, symbol, exchange, interval, timestamp,
                open, high, low, close, volume, oi
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ON CONFLICT (instrument_token, interval, timestamp) 
            DO UPDATE SET
                open = EXCLUDED.open,
                high = EXCLUDED.high,
                low = EXCLUDED.low,
                close = EXCLUDED.close,
                volume = EXCLUDED.volume,
                oi = EXCLUDED.oi,
                updated_at = CURRENT_TIMESTAMP
            RETURNING *
            "#
        )
        .bind(&data.instrument_token)
        .bind(&data.symbol)
        .bind(&data.exchange)
        .bind(&data.interval)
        .bind(&data.timestamp)
        .bind(&data.open)
        .bind(&data.high)
        .bind(&data.low)
        .bind(&data.close)
        .bind(&data.volume)
        .bind(&data.oi)
        .fetch_one(&self.pool)
        .await?;

        Ok(record)
    }

    /// Bulk insert historical data (more efficient for large datasets)
    pub async fn bulk_insert(&self, data_list: &[CreateHistoricalData]) -> Result<i64> {
        if data_list.is_empty() {
            return Ok(0);
        }

        let mut query_builder = sqlx::QueryBuilder::new(
            r#"
            INSERT INTO historical_data (
                instrument_token, symbol, exchange, interval, timestamp,
                open, high, low, close, volume, oi
            ) 
            "#
        );

        query_builder.push_values(data_list, |mut b, data| {
            b.push_bind(&data.instrument_token)
                .push_bind(&data.symbol)
                .push_bind(&data.exchange)
                .push_bind(&data.interval)
                .push_bind(&data.timestamp)
                .push_bind(&data.open)
                .push_bind(&data.high)
                .push_bind(&data.low)
                .push_bind(&data.close)
                .push_bind(&data.volume)
                .push_bind(&data.oi);
        });

        query_builder.push(
            r#"
            ON CONFLICT (instrument_token, interval, timestamp) 
            DO UPDATE SET
                open = EXCLUDED.open,
                high = EXCLUDED.high,
                low = EXCLUDED.low,
                close = EXCLUDED.close,
                volume = EXCLUDED.volume,
                oi = EXCLUDED.oi,
                updated_at = CURRENT_TIMESTAMP
            "#
        );

        let query = query_builder.build();
        let result = query.execute(&self.pool).await?;
        
        Ok(result.rows_affected() as i64)
    }

    /// Get historical data by query parameters
    pub async fn get_data(&self, query: &HistoricalDataQuery) -> Result<Vec<HistoricalData>> {
        let mut sql = String::from(
            r#"
            SELECT * FROM historical_data 
            WHERE 1=1
            "#
        );

        let mut bind_values: Vec<Box<dyn sqlx::Encode<'_, sqlx::Postgres> + Send + '_>> = Vec::new();
        let mut param_count = 0;

        if let Some(instrument_token) = &query.instrument_token {
            param_count += 1;
            sql.push_str(&format!(" AND instrument_token = ${}", param_count));
            bind_values.push(Box::new(instrument_token));
        }

        if let Some(symbol) = &query.symbol {
            param_count += 1;
            sql.push_str(&format!(" AND symbol = ${}", param_count));
            bind_values.push(Box::new(symbol));
        }

        if let Some(exchange) = &query.exchange {
            param_count += 1;
            sql.push_str(&format!(" AND exchange = ${}", param_count));
            bind_values.push(Box::new(exchange));
        }

        if let Some(interval) = &query.interval {
            param_count += 1;
            sql.push_str(&format!(" AND interval = ${}", param_count));
            bind_values.push(Box::new(interval));
        }

        if let Some(from_date) = &query.from_date {
            param_count += 1;
            sql.push_str(&format!(" AND timestamp >= ${}", param_count));
            bind_values.push(Box::new(from_date));
        }

        if let Some(to_date) = &query.to_date {
            param_count += 1;
            sql.push_str(&format!(" AND timestamp <= ${}", param_count));
            bind_values.push(Box::new(to_date));
        }

        sql.push_str(" ORDER BY timestamp DESC");

        if let Some(limit) = &query.limit {
            param_count += 1;
            sql.push_str(&format!(" LIMIT ${}", param_count));
            bind_values.push(Box::new(limit));
        }

        // Note: This is a simplified version. In practice, you'd need to handle the dynamic binding more carefully
        // For now, let's use a simpler approach with optional parameters
        let records = sqlx::query_as::<_, HistoricalData>(&sql)
            .fetch_all(&self.pool)
            .await?;

        Ok(records)
    }

    /// Get latest timestamp for an instrument and interval
    pub async fn get_latest_timestamp(&self, instrument_token: i64, interval: &str) -> Result<Option<DateTime<Utc>>> {
        let result: Option<(DateTime<Utc>,)> = sqlx::query_as(
            r#"
            SELECT timestamp 
            FROM historical_data 
            WHERE instrument_token = $1 AND interval = $2
            ORDER BY timestamp DESC 
            LIMIT 1
            "#
        )
        .bind(instrument_token)
        .bind(interval)
        .fetch_optional(&self.pool)
        .await?;

        Ok(result.map(|(timestamp,)| timestamp))
    }

    /// Get last timestamp for an instrument and interval (alias for get_latest_timestamp)
    pub async fn get_last_timestamp(&self, instrument_token: i64, interval: &str) -> Result<Option<DateTime<Utc>>> {
        self.get_latest_timestamp(instrument_token, interval).await
    }

    /// Check if data exists for a specific date range
    pub async fn data_exists(&self, instrument_token: i64, interval: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<bool> {
        let count: (i64,) = sqlx::query_as(
            r#"
            SELECT COUNT(*) 
            FROM historical_data 
            WHERE instrument_token = $1 
                AND interval = $2
                AND timestamp >= $3 
                AND timestamp <= $4
            "#
        )
        .bind(instrument_token)
        .bind(interval)
        .bind(from)
        .bind(to)
        .fetch_one(&self.pool)
        .await?;

        Ok(count.0 > 0)
    }

    /// Get data count statistics
    pub async fn get_stats(&self) -> Result<(i64, i64, Vec<(String, i64)>)> {
        // Total records
        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM historical_data")
            .fetch_one(&self.pool)
            .await?;

        // Unique instruments
        let instruments: (i64,) = sqlx::query_as("SELECT COUNT(DISTINCT instrument_token) FROM historical_data")
            .fetch_one(&self.pool)
            .await?;

        // Records by interval
        let by_interval: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT interval, COUNT(*) 
            FROM historical_data 
            GROUP BY interval 
            ORDER BY COUNT(*) DESC
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok((total.0, instruments.0, by_interval))
    }

    /// Delete old data (for cleanup/maintenance)
    pub async fn delete_old_data(&self, interval: &str, older_than: DateTime<Utc>) -> Result<i64> {
        let result = sqlx::query(
            r#"
            DELETE FROM historical_data 
            WHERE interval = $1 AND timestamp < $2
            "#
        )
        .bind(interval)
        .bind(older_than)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() as i64)
    }
}
