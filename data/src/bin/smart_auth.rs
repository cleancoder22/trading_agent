use anyhow::Result;
use chrono::{Local, NaiveTime, TimeZone};
use clap::Command;
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use std::fs;
use tracing::{error, info, warn};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let matches = Command::new("Smart Kite Authentication")
        .version("1.0")
        .about("Intelligent Kite Connect authentication with token persistence")
        .subcommand(
            Command::new("auto")
                .about("Automatically handle authentication with minimal manual intervention")
        )
        .subcommand(
            Command::new("force")
                .about("Force new authentication (ignore existing token)")
        )
        .subcommand(
            Command::new("status")
                .about("Check current authentication status")
        )
        .get_matches();

    match matches.subcommand() {
        Some(("auto", _)) => handle_auto_auth().await,
        Some(("force", _)) => handle_force_auth().await,
        Some(("status", _)) => handle_status_check().await,
        _ => {
            println!("🚀 Smart Kite Authentication");
            println!("=============================");
            println!();
            println!("Available commands:");
            println!("  auto   - Automatically handle authentication");
            println!("  force  - Force new authentication");
            println!("  status - Check authentication status");
            println!();
            println!("Usage: cargo run --bin smart_auth [COMMAND]");
            Ok(())
        }
    }
}

async fn handle_auto_auth() -> Result<()> {
    info!("🤖 Starting intelligent authentication...");
    
    // Try to load existing configuration
    let config = load_config()?;
    
    // Check if we have an existing access token
    if let Some(ref token) = config.kite.access_token {
        info!("📋 Found existing access token, validating...");
        
        let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
        
        // Validate the existing token
        match auth.validate_access_token(token).await {
            Ok(true) => {
                info!("✅ Existing access token is valid!");
                
                // Check how much time is left
                let expiry_info = get_token_expiry_info();
                info!("⏰ Token expires: {}", expiry_info);
                
                println!("🎉 Authentication successful! Your access token is valid.");
                println!("📊 Token expires: {}", expiry_info);
                return Ok(());
            }
            Ok(false) => {
                warn!("⚠️  Access token is invalid, need to re-authenticate");
            }
            Err(e) => {
                warn!("⚠️  Error validating token: {}, attempting re-authentication", e);
            }
        }
    } else {
        info!("🔑 No existing access token found");
    }

    // Need to authenticate
    info!("🔄 Starting authentication flow...");
    perform_interactive_auth().await
}

async fn handle_force_auth() -> Result<()> {
    info!("🔄 Force authentication requested");
    perform_interactive_auth().await
}

async fn handle_status_check() -> Result<()> {
    let config = load_config()?;
    
    println!("🔍 Authentication Status Check");
    println!("==============================");
    
    if let Some(ref token) = config.kite.access_token {
        let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
        
        match auth.validate_access_token(token).await {
            Ok(true) => {
                let expiry_info = get_token_expiry_info();
                println!("✅ Status: AUTHENTICATED");
                println!("🔑 Token: Valid");
                println!("⏰ Expires: {}", expiry_info);
                
                // Try to get user profile for additional verification
                match auth.get_user_profile(token).await {
                    Ok(profile) => {
                        println!("👤 User: {} ({})", profile.user_name, profile.user_id);
                        println!("🏢 Broker: {}", profile.broker);
                        println!("📊 Exchanges: {}", profile.exchanges.join(", "));
                    }
                    Err(e) => {
                        warn!("Could not fetch user profile: {}", e);
                    }
                }
            }
            Ok(false) => {
                println!("❌ Status: TOKEN INVALID");
                println!("🔑 Token: Expired or invalid");
                println!("💡 Run: cargo run --bin smart_auth auto");
            }
            Err(e) => {
                println!("⚠️  Status: ERROR");
                println!("🔑 Token: Validation failed - {}", e);
                println!("💡 Run: cargo run --bin smart_auth force");
            }
        }
    } else {
        println!("❌ Status: NOT AUTHENTICATED");
        println!("🔑 Token: None found");
        println!("💡 Run: cargo run --bin smart_auth auto");
    }
    
    Ok(())
}

async fn perform_interactive_auth() -> Result<()> {
    let config = load_config()?;
    let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
    
    // Generate login URL
    let login_url = auth.get_login_url(None);
    
    println!();
    println!("🚀 Kite Connect Authentication Required");
    println!("========================================");
    println!();
    println!("1️⃣  Please visit this URL to login:");
    println!("   {}", login_url);
    println!();
    
    // Try to open browser
    if let Err(_) = open::that(&login_url) {
        warn!("Could not open browser automatically");
        println!("⚠️  Could not open browser automatically. Please copy the URL above.");
    } else {
        println!("🌐 Opening browser...");
    }
    
    println!();
    println!("2️⃣  After login, you'll be redirected to a URL like:");
    println!("   http://your-redirect-url?request_token=XXXXXXXX&action=login&status=success");
    println!();
    print!("3️⃣  Please paste the request_token here: ");
    
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    let request_token = input.trim();
    
    if request_token.is_empty() {
        error!("❌ No request token provided");
        return Err(anyhow::anyhow!("Request token is required"));
    }
    
    info!("🔄 Exchanging request token for access token...");
    
    // Exchange token
    match auth.get_access_token(request_token).await {
        Ok(response) => {
            info!("✅ Authentication successful!");
            
            // Update .env file
            update_env_file(&response.access_token)?;
            
            let expiry_info = get_token_expiry_info();
            
            println!();
            println!("🎉 Authentication Successful!");
            println!("==============================");
            println!("👤 User: {} ({})", response.user_name, response.user_id);
            println!("🏢 Broker: {}", response.broker);
            println!("📊 Exchanges: {}", response.exchanges.join(", "));
            println!("⏰ Token expires: {}", expiry_info);
            println!("💾 Access token saved to .env file");
            println!();
            println!("💡 Next time, just run: cargo run --bin smart_auth auto");
            
            Ok(())
        }
        Err(e) => {
            error!("❌ Authentication failed: {}", e);
            Err(e)
        }
    }
}

fn get_token_expiry_info() -> String {
    let now = Local::now();
    let tomorrow = now.date_naive().succ_opt().unwrap();
    let expiry_time = Local.from_local_datetime(&tomorrow.and_time(NaiveTime::from_hms_opt(6, 0, 0).unwrap())).unwrap();
    
    let duration = expiry_time.signed_duration_since(now);
    
    if duration.num_hours() > 0 {
        format!("in {} hours {} minutes", duration.num_hours(), duration.num_minutes() % 60)
    } else if duration.num_minutes() > 0 {
        format!("in {} minutes", duration.num_minutes())
    } else {
        "expired".to_string()
    }
}

fn update_env_file(access_token: &str) -> Result<()> {
    // Try to update parent directory .env file first, fallback to current directory
    let env_paths = ["../.env", ".env"];
    
    for env_path in &env_paths {
        if std::fs::metadata(env_path).is_ok() {
            info!("Updating .env file at: {}", env_path);
            return update_specific_env_file(env_path, access_token);
        }
    }
    
    // If no .env file found, create one in current directory
    info!("Creating new .env file in current directory");
    update_specific_env_file(".env", access_token)
}

fn update_specific_env_file(env_path: &str, access_token: &str) -> Result<()> {
    // Read existing .env file
    let mut lines = if fs::metadata(env_path).is_ok() {
        fs::read_to_string(env_path)?
            .lines()
            .map(|s| s.to_string())
            .collect::<Vec<String>>()
    } else {
        Vec::new()
    };
    
    // Find and update or add the KITE_ACCESS_TOKEN line
    let token_line = format!("KITE_ACCESS_TOKEN={}", access_token);
    let mut found = false;
    
    for line in &mut lines {
        if line.starts_with("KITE_ACCESS_TOKEN=") {
            *line = token_line.clone();
            found = true;
            break;
        }
    }
    
    if !found {
        lines.push(token_line);
    }
    
    // Write back to file
    fs::write(env_path, lines.join("\n"))?;
    
    Ok(())
}
