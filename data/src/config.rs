use anyhow;
use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;
use std::env;

#[derive(Debug, Deserialize, Clone)]
pub struct KiteConfig {
    pub api_key: String,
    pub api_secret: String,
    pub access_token: Option<String>, // Optional because it's obtained during login
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    pub timescale_url: String,
    pub questdb_url: String,
    pub redis_url: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    pub kite: KiteConfig,
    pub database: DatabaseConfig,
    pub log_level: String,
    pub market_data_workers: usize,
    pub api_rate_limit: u32,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let config = Config::builder()
            // Start with default values
            .set_default("log_level", "info")?
            .set_default("market_data_workers", 4)?
            .set_default("api_rate_limit", 100)?
            
            // Load from config file if it exists
            .add_source(File::with_name("config/default").required(false))
            .add_source(File::with_name("config/local").required(false))
            
            // Override with environment variables
            .add_source(Environment::with_prefix("MATRIX_MIND"))
            
            // Build the configuration
            .build()?;

        // Manual validation and construction for better error messages
        let kite_config = KiteConfig {
            api_key: config.get_string("kite.api_key")
                .or_else(|_| env::var("KITE_API_KEY"))
                .map_err(|_| ConfigError::Message("KITE_API_KEY is required".to_string()))?,
            api_secret: config.get_string("kite.api_secret")
                .or_else(|_| env::var("KITE_API_SECRET"))
                .map_err(|_| ConfigError::Message("KITE_API_SECRET is required".to_string()))?,
            access_token: config.get_string("kite.access_token")
                .or_else(|_| env::var("KITE_ACCESS_TOKEN"))
                .ok(),
        };

        let database_config = DatabaseConfig {
            timescale_url: config.get_string("database.timescale_url")
                .or_else(|_| env::var("DATABASE_URL"))
                .unwrap_or_else(|_| "postgresql://matrix_user:matrix_password@localhost:5432/matrix_mind".to_string()),
            questdb_url: config.get_string("database.questdb_url")
                .or_else(|_| env::var("QUESTDB_URL"))
                .unwrap_or_else(|_| "http://localhost:9000".to_string()),
            redis_url: config.get_string("database.redis_url")
                .or_else(|_| env::var("REDIS_URL"))
                .unwrap_or_else(|_| "redis://localhost:6379".to_string()),
        };

        Ok(AppConfig {
            kite: kite_config,
            database: database_config,
            log_level: config.get_string("log_level").unwrap_or_else(|_| "info".to_string()),
            market_data_workers: config.get_int("market_data_workers").unwrap_or(4) as usize,
            api_rate_limit: config.get_int("api_rate_limit").unwrap_or(100) as u32,
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.kite.api_key.is_empty() {
            return Err("Kite API key cannot be empty".to_string());
        }
        
        if self.kite.api_secret.is_empty() {
            return Err("Kite API secret cannot be empty".to_string());
        }

        // Validate API key format (basic check)
        if self.kite.api_key.len() < 10 {
            return Err("Kite API key appears to be invalid (too short)".to_string());
        }

        Ok(())
    }
}

// Example usage in your application
pub fn load_config() -> Result<AppConfig, anyhow::Error> {
    // Try to load environment variables from .env file in parent directory first
    if let Err(_) = dotenvy::from_path("../.env") {
        // If parent .env doesn't exist, try current directory
        dotenvy::dotenv().ok();
    }
    
    let config = AppConfig::from_env().map_err(anyhow::Error::from)?;
    config.validate().map_err(|e| anyhow::anyhow!("{}", e))?;
    
    // Log configuration (without sensitive data)
    tracing::info!("Configuration loaded successfully");
    tracing::info!("API Key: {}***", &config.kite.api_key[..4]);
    tracing::info!("Database: TimescaleDB={}, QuestDB={}", 
        config.database.timescale_url.contains("localhost"),
        config.database.questdb_url.contains("localhost")
    );
    
    Ok(config)
}
