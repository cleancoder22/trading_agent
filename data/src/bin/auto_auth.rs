use anyhow::Result;
use chrono::{Local, NaiveTime, TimeZone};
use clap::Command;
use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;
use std::fs;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::Duration;
use tracing::{error, info, warn};
use warp::Filter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let matches = Command::new("Fully Automated Kite Authentication")
        .version("1.0")
        .about("Zero-intervention Kite Connect authentication with automatic token capture")
        .subcommand(
            Command::new("run")
                .about("Start automated authentication with local server")
        )
        .subcommand(
            Command::new("status")
                .about("Check current authentication status")
        )
        .get_matches();

    match matches.subcommand() {
        Some(("run", _)) => handle_automated_auth().await,
        Some(("status", _)) => handle_status_check().await,
        _ => {
            println!("🤖 Fully Automated Kite Authentication");
            println!("=======================================");
            println!();
            println!("Available commands:");
            println!("  run    - Start automated authentication");
            println!("  status - Check authentication status");
            println!();
            println!("Usage: cargo run --bin auto_auth [COMMAND]");
            Ok(())
        }
    }
}

async fn handle_automated_auth() -> Result<()> {
    info!("🤖 Starting fully automated authentication...");
    
    // Load configuration
    let config = load_config()?;
    
    // Check if we have a valid existing token first
    if let Some(ref token) = config.kite.access_token {
        info!("📋 Found existing access token, validating...");
        
        let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
        
        match auth.validate_access_token(token).await {
            Ok(true) => {
                let expiry_info = get_token_expiry_info();
                info!("✅ Existing access token is valid!");
                
                println!("🎉 Already Authenticated!");
                println!("=========================");
                println!("✅ Your access token is valid");
                println!("⏰ Token expires: {}", expiry_info);
                println!("🚀 Ready for trading operations!");
                return Ok(());
            }
            Ok(false) => {
                warn!("⚠️  Access token is invalid, starting automated re-authentication");
            }
            Err(e) => {
                warn!("⚠️  Error validating token: {}, starting automated re-authentication", e);
            }
        }
    }

    // Start automated authentication flow
    println!("🤖 Starting Automated Authentication");
    println!("====================================");
    println!("🔧 Setting up local capture server on http://localhost:4004");
    
    // Shared state for capturing the request token
    let captured_token = Arc::new(Mutex::new(None::<String>));
    let captured_token_clone = captured_token.clone();
    
    // Create the callback route that Kite will redirect to
    let callback = warp::path::end()
        .and(warp::query::<std::collections::HashMap<String, String>>())
        .and(warp::any().map(move || captured_token_clone.clone()))
        .and_then(handle_callback);
    
    // Create a simple success page route
    let success_page = warp::path("success").map(|| {
        warp::reply::html(r#"
        <!DOCTYPE html>
        <html>
        <head>
            <title>Kite Authentication Success</title>
            <style>
                body { font-family: Arial, sans-serif; text-align: center; margin-top: 100px; background: #f0f8ff; }
                .container { max-width: 600px; margin: 0 auto; padding: 40px; background: white; border-radius: 10px; box-shadow: 0 4px 6px rgba(0,0,0,0.1); }
                .success { color: #28a745; font-size: 24px; margin-bottom: 20px; }
                .instruction { color: #666; font-size: 16px; }
            </style>
        </head>
        <body>
            <div class="container">
                <div class="success">✅ Authentication Successful!</div>
                <div class="instruction">
                    Your access token has been captured automatically.<br>
                    You can close this browser window and return to your terminal.
                </div>
            </div>
        </body>
        </html>
        "#)
    });
    
    let routes = callback.or(success_page);
    
    // Start the server
    let server = warp::serve(routes).run(([127, 0, 0, 1], 4004));
    
    println!("🌐 Local server started on http://localhost:4004");
    println!("🔗 Opening Kite Connect login page...");
    
    // Generate login URL and open browser
    let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);
    let login_url = auth.get_login_url(None);
    
    println!("🚀 Login URL: {}", login_url);
    
    if let Err(_) = open::that(&login_url) {
        warn!("Could not open browser automatically");
        println!("⚠️  Please manually open: {}", login_url);
    }
    
    println!("⏳ Waiting for authentication callback...");
    println!("   (Complete the login in your browser - this will happen automatically)");
    
    // Wait for the callback with timeout
    let server_handle = tokio::spawn(server);
    
    // Poll for the captured token
    let token = loop {
        {
            let captured = captured_token.lock().await;
            if let Some(ref token) = *captured {
                break token.clone();
            }
        }
        
        // Check if server is still running
        if server_handle.is_finished() {
            return Err(anyhow::anyhow!("Server stopped unexpectedly"));
        }
        
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    
    println!("🎯 Request token captured automatically: {}...", &token[..8]);
    
    // Exchange token
    info!("🔄 Exchanging request token for access token...");
    
    match auth.get_access_token(&token).await {
        Ok(response) => {
            info!("✅ Authentication successful!");
            
            // Update .env file
            update_env_file(&response.access_token)?;
            
            let expiry_info = get_token_expiry_info();
            
            println!("🎉 Fully Automated Authentication Complete!");
            println!("===========================================");
            println!("👤 User: {} ({})", response.user_name, response.user_id);
            println!("🏢 Broker: {}", response.broker);
            println!("📊 Exchanges: {}", response.exchanges.join(", "));
            println!("⏰ Token expires: {}", expiry_info);
            println!("💾 Access token saved to .env file");
            println!("🚀 Ready for trading operations!");
            
            Ok(())
        }
        Err(e) => {
            error!("❌ Token exchange failed: {}", e);
            Err(e)
        }
    }
}

async fn handle_callback(
    params: std::collections::HashMap<String, String>,
    captured_token: Arc<Mutex<Option<String>>>,
) -> Result<Box<dyn warp::Reply>, warp::Rejection> {
    info!("📥 Received callback with parameters: {:?}", params);
    
    if let Some(request_token) = params.get("request_token") {
        if let Some(status) = params.get("status") {
            if status == "success" {
                info!("✅ Authentication successful, capturing token");
                
                // Store the captured token
                {
                    let mut captured = captured_token.lock().await;
                    *captured = Some(request_token.clone());
                }
                
                // Redirect to success page
                return Ok(Box::new(warp::redirect::found(warp::http::Uri::from_static("/success"))));
            }
        }
    }
    
    // If we get here, something went wrong
    warn!("⚠️  Invalid callback parameters");
    Ok(Box::new(warp::reply::with_status(
        "Authentication failed or invalid parameters",
        warp::http::StatusCode::BAD_REQUEST,
    )))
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
                
                // Try to get user profile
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
                println!("💡 Run: cargo run --bin auto_auth run");
            }
            Err(e) => {
                println!("⚠️  Status: ERROR");
                println!("🔑 Token: Validation failed - {}", e);
                println!("💡 Run: cargo run --bin auto_auth run");
            }
        }
    } else {
        println!("❌ Status: NOT AUTHENTICATED");
        println!("🔑 Token: None found");
        println!("💡 Run: cargo run --bin auto_auth run");
    }
    
    Ok(())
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
