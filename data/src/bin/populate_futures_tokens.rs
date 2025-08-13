use anyhow::{Context, Result};
use matrix_mind_data::database::models::UnderlyingAssetRepository;
use matrix_mind_data::processors::futures_contracts::FuturesContractManager;
use sqlx::postgres::PgPoolOptions;
use std::env;
use tracing::{info, warn, error, debug};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    // Load environment variables from parent .env file
    let env_path = std::path::Path::new("../.env");
    if env_path.exists() {
        dotenvy::from_path(env_path).context("Failed to load .env file from parent directory")?;
        info!("🔧 Loaded environment variables from parent .env file");
    } else {
        warn!("⚠️  No .env file found in parent directory, using system environment");
    }

    info!("🚀 Starting Futures Contract Token Population");

    // Get API key and access token from environment
    let api_key = env::var("KITE_API_KEY")
        .context("KITE_API_KEY environment variable not set")?;
    
    let access_token = env::var("KITE_ACCESS_TOKEN")
        .context("KITE_ACCESS_TOKEN environment variable not set")?;

    let database_url = env::var("DATABASE_URL")
        .context("DATABASE_URL environment variable not set")?;

    // Create database connection pool
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
        .context("Failed to connect to database")?;

    info!("📦 Connected to database successfully");

    // Run migration first
    info!("🔄 Running migration to add futures contract token columns...");
    let migration_result = sqlx::query(include_str!("../../migrations/004_add_futures_contract_tokens.sql"))
        .execute(&pool)
        .await;

    match migration_result {
        Ok(_) => info!("✅ Migration completed successfully"),
        Err(e) => {
            warn!("⚠️ Migration may have already been applied: {}", e);
            info!("📋 Continuing with token population...");
        }
    }

    // Initialize repositories and managers
    let asset_repo = UnderlyingAssetRepository::new(pool.clone());
    let futures_manager = FuturesContractManager::new();

    // Get all active underlying assets
    info!("📊 Fetching active underlying assets from database...");
    let underlying_assets = asset_repo.get_active().await
        .context("Failed to fetch underlying assets")?;

    info!("🎯 Found {} active underlying assets", underlying_assets.len());

    // Fetch and categorize futures contracts
    info!("🔍 Fetching and categorizing futures contracts from Kite Connect...");
    let futures_tokens_map = futures_manager.get_categorized_futures(&api_key, &access_token).await
        .context("Failed to fetch and categorize futures contracts")?;

    info!("📈 Found futures contracts for {} underlying assets", futures_tokens_map.len());

    // Update each underlying asset with futures contract tokens
    let mut updated_count = 0;
    let mut not_found_count = 0;

    for asset in underlying_assets {
        if let Some(futures_tokens) = futures_tokens_map.get(&asset.symbol) {
            debug!("🔄 Updating futures tokens for {}", asset.symbol);
            
            match asset_repo.update_futures_tokens(
                &asset.symbol,
                futures_tokens.current_month,
                futures_tokens.next_month,
                futures_tokens.far_month,
            ).await {
                Ok(updated_asset) => {
                    let contract_count = futures_tokens.contract_count();
                    info!("✅ Updated {} with {} futures contracts (Current: {:?}, Next: {:?}, Far: {:?})", 
                        updated_asset.symbol,
                        contract_count,
                        futures_tokens.current_month,
                        futures_tokens.next_month,
                        futures_tokens.far_month
                    );
                    updated_count += 1;
                }
                Err(e) => {
                    error!("❌ Failed to update futures tokens for {}: {}", asset.symbol, e);
                }
            }
        } else {
            warn!("⚠️ No futures contracts found for underlying asset: {}", asset.symbol);
            not_found_count += 1;
        }
    }

    // Print summary statistics
    info!("📊 Population Summary:");
    info!("   ✅ Updated assets: {}", updated_count);
    info!("   ⚠️ Assets without futures: {}", not_found_count);

    // Get and display final statistics
    let token_stats = asset_repo.get_futures_token_stats().await
        .context("Failed to get futures token statistics")?;

    info!("📈 Final Futures Token Statistics:");
    info!("   📋 Total active assets: {}", token_stats.0);
    info!("   🔄 Current month populated: {}", token_stats.1);
    info!("   ➡️ Next month populated: {}", token_stats.2);
    info!("   🔮 Far month populated: {}", token_stats.3);

    // Display coverage percentages
    if token_stats.0 > 0 {
        let current_coverage = (token_stats.1 as f64 / token_stats.0 as f64) * 100.0;
        let next_coverage = (token_stats.2 as f64 / token_stats.0 as f64) * 100.0;
        let far_coverage = (token_stats.3 as f64 / token_stats.0 as f64) * 100.0;

        info!("📊 Coverage Percentages:");
        info!("   🔄 Current month: {:.1}%", current_coverage);
        info!("   ➡️ Next month: {:.1}%", next_coverage);
        info!("   🔮 Far month: {:.1}%", far_coverage);
    }

    info!("🎉 Futures Contract Token Population Completed!");

    Ok(())
}
