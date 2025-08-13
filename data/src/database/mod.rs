pub mod models;

use anyhow::Result;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;
use tracing::info;
use url::Url;

/// Database configuration
#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
    pub idle_timeout: Duration,
    pub max_lifetime: Duration,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "postgresql://localhost/trading_agent".to_string(),
            max_connections: 10,
            min_connections: 1,
            acquire_timeout: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(600), // 10 minutes
            max_lifetime: Duration::from_secs(3600), // 1 hour
        }
    }
}

/// Database connection manager
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// Create new database connection with configuration
    pub async fn new(config: DatabaseConfig) -> Result<Self> {
        info!("🔌 Connecting to database: {}", mask_db_url(&config.url));

        let pool = PgPoolOptions::new()
            .max_connections(config.max_connections)
            .min_connections(config.min_connections)
            .acquire_timeout(config.acquire_timeout)
            .idle_timeout(config.idle_timeout)
            .max_lifetime(config.max_lifetime)
            .connect(&config.url)
            .await?;

        info!("✅ Database connection established");

        Ok(Self { pool })
    }

    /// Create database connection from environment
    pub async fn from_env() -> Result<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgresql://localhost/trading_agent".to_string());

        let config = DatabaseConfig {
            url: database_url,
            ..Default::default()
        };

        Self::new(config).await
    }

    /// Create database connection from URL string
    pub async fn from_url(url: &str) -> Result<Self> {
        let config = DatabaseConfig {
            url: url.to_string(),
            ..Default::default()
        };

        Self::new(config).await
    }

    /// Get the connection pool
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Test the database connection
    pub async fn test_connection(&self) -> Result<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await?;

        info!("✅ Database connection test successful");
        Ok(())
    }

    /// Run database migrations
    pub async fn migrate(&self) -> Result<()> {
        info!("🔄 Running database migrations...");

        // For now, we'll run migrations manually
        // In the future, we can use sqlx::migrate!() macro
        info!("⚠️ Please run migrations manually using the SQL files in migrations/");
        
        Ok(())
    }

    /// Get database statistics
    pub async fn get_stats(&self) -> Result<DatabaseStats> {
        let pool_stats = self.pool.size();
        
        // Get table counts
        let underlying_count = sqlx::query!(
            "SELECT COUNT(*) as count FROM underlying_assets_futures"
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|r| r.count.unwrap_or(0))
        .unwrap_or(0);

        Ok(DatabaseStats {
            pool_size: pool_stats,
            underlying_assets_count: underlying_count,
        })
    }

    /// Close the database connection
    pub async fn close(&self) {
        self.pool.close().await;
        info!("🔌 Database connection closed");
    }
}

/// Database statistics
#[derive(Debug)]
pub struct DatabaseStats {
    pub pool_size: u32,
    pub underlying_assets_count: i64,
}

/// Mask sensitive parts of database URL for logging
fn mask_db_url(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        let mut masked = parsed.clone();
        if parsed.password().is_some() {
            let _ = masked.set_password(Some("***"));
        }
        masked.to_string()
    } else {
        "***".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_db_url() {
        let url = "postgresql://user:password@localhost:5432/database";
        let masked = mask_db_url(url);
        assert!(masked.contains("***"));
        assert!(!masked.contains("password"));
    }

    #[test]
    fn test_default_config() {
        let config = DatabaseConfig::default();
        assert_eq!(config.max_connections, 10);
        assert_eq!(config.min_connections, 1);
    }
}
