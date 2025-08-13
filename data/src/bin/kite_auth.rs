use clap::{Arg, Command};
use std::io::{self, Write};
use anyhow::Result;

use matrix_mind_data::config::load_config;
use matrix_mind_data::kite::auth::KiteAuth;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();

    let matches = Command::new("kite-auth")
        .version("1.0")
        .about("Kite Connect Authentication Tool")
        .subcommand(
            Command::new("login")
                .about("Start the login flow to get access token")
                .arg(
                    Arg::new("redirect-params")
                        .long("redirect-params")
                        .value_name("PARAMS")
                        .help("Optional redirect parameters")
                )
        )
        .subcommand(
            Command::new("exchange")
                .about("Exchange request token for access token")
                .arg(
                    Arg::new("request-token")
                        .long("request-token")
                        .value_name("TOKEN")
                        .help("The request token from login callback")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("validate")
                .about("Validate an existing access token")
                .arg(
                    Arg::new("access-token")
                        .long("access-token")
                        .value_name("TOKEN")
                        .help("The access token to validate")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("interactive")
                .about("Interactive login flow")
        )
        .get_matches();

    // Load configuration
    let config = load_config()?;
    let auth = KiteAuth::new(&config.kite.api_key, &config.kite.api_secret);

    match matches.subcommand() {
        Some(("login", sub_matches)) => {
            let redirect_params = sub_matches.get_one::<String>("redirect-params").map(|s| s.as_str());
            let login_url = auth.get_login_url(redirect_params);
            
            println!("🔗 Please visit the following URL to login:");
            println!("{}", login_url);
            println!("\n📋 After login, you'll be redirected to your registered URL with a 'request_token' parameter.");
            println!("💡 Copy the request_token and use: cargo run --bin kite-auth exchange --request-token <token>");
        }
        
        Some(("exchange", sub_matches)) => {
            let request_token = sub_matches.get_one::<String>("request-token").unwrap();
            
            println!("🔄 Exchanging request token for access token...");
            
            match auth.get_access_token(request_token).await {
                Ok(session) => {
                    println!("✅ Successfully authenticated!");
                    println!("👤 User: {} ({})", session.user_name, session.user_id);
                    println!("📧 Email: {}", session.email);
                    println!("🏢 Broker: {}", session.broker);
                    println!("📈 Exchanges: {}", session.exchanges.join(", "));
                    println!("\n🔑 ACCESS TOKEN:");
                    println!("{}", session.access_token);
                    println!("\n💾 Add this to your .env file:");
                    println!("KITE_ACCESS_TOKEN={}", session.access_token);
                    
                    // Write to .env file
                    if let Err(e) = append_to_env_file(&session.access_token) {
                        println!("⚠️  Could not update .env file: {}", e);
                        println!("📝 Please manually add the token to your .env file");
                    } else {
                        println!("✅ Updated .env file with access token");
                    }
                }
                Err(e) => {
                    eprintln!("❌ Authentication failed: {}", e);
                    std::process::exit(1);
                }
            }
        }
        
        Some(("validate", sub_matches)) => {
            let access_token = sub_matches.get_one::<String>("access-token").unwrap();
            
            println!("🔍 Validating access token...");
            
            match auth.validate_access_token(access_token).await {
                Ok(true) => println!("✅ Access token is valid"),
                Ok(false) => {
                    println!("❌ Access token is invalid or expired");
                    std::process::exit(1);
                }
                Err(e) => {
                    eprintln!("❌ Validation failed: {}", e);
                    std::process::exit(1);
                }
            }
        }
        
        Some(("interactive", _)) => {
            run_interactive_flow(&auth).await?;
        }
        
        _ => {
            println!("Use --help for usage information");
        }
    }

    Ok(())
}

async fn run_interactive_flow(auth: &KiteAuth) -> Result<()> {
    println!("🚀 Kite Connect Interactive Authentication");
    println!("==========================================\n");

    // Step 1: Generate login URL
    let login_url = auth.get_login_url(None);
    println!("1️⃣  Please visit this URL to login:");
    println!("   {}\n", login_url);

    // Try to open URL in browser
    if let Err(_) = open::that(&login_url) {
        println!("💡 Copy the URL above and paste it in your browser");
    } else {
        println!("🌐 Opening browser...");
    }

    // Step 2: Get request token from user
    print!("\n2️⃣  After login, paste the request_token here: ");
    io::stdout().flush()?;
    
    let mut request_token = String::new();
    io::stdin().read_line(&mut request_token)?;
    let request_token = request_token.trim();

    if request_token.is_empty() {
        return Err(anyhow::anyhow!("Request token cannot be empty"));
    }

    // Step 3: Exchange token
    println!("\n3️⃣  Exchanging token...");
    
    match auth.get_access_token(request_token).await {
        Ok(session) => {
            println!("\n✅ SUCCESS! Authentication completed");
            println!("================================");
            println!("👤 User: {} ({})", session.user_name, session.user_id);
            println!("📧 Email: {}", session.email);
            println!("🏢 Broker: {}", session.broker);
            println!("📈 Exchanges: {}", session.exchanges.join(", "));
            println!("⏰ Login Time: {}", session.login_time);
            
            println!("\n🔑 Your Access Token:");
            println!("{}", session.access_token);
            
            // Update .env file
            match append_to_env_file(&session.access_token) {
                Ok(_) => println!("\n✅ Updated .env file with your access token"),
                Err(e) => {
                    println!("\n⚠️  Could not update .env file: {}", e);
                    println!("📝 Please manually add this line to your .env file:");
                    println!("KITE_ACCESS_TOKEN={}", session.access_token);
                }
            }
            
            println!("\n🎉 You're all set! Your trading system can now access Kite Connect API.");
        }
        Err(e) => {
            return Err(anyhow::anyhow!("Authentication failed: {}", e));
        }
    }

    Ok(())
}

fn append_to_env_file(access_token: &str) -> Result<()> {
    use std::io::{BufRead, BufReader};

    let env_path = ".env";
    
    // Check if .env exists, create if not
    if !std::path::Path::new(env_path).exists() {
        std::fs::copy("config/env.template", env_path)?;
    }

    // Read current .env content
    let file = std::fs::File::open(env_path)?;
    let reader = BufReader::new(file);
    let mut lines: Vec<String> = reader.lines().collect::<Result<_, _>>()?;
    
    // Look for existing KITE_ACCESS_TOKEN line
    let mut found = false;
    for line in &mut lines {
        if line.starts_with("KITE_ACCESS_TOKEN=") {
            *line = format!("KITE_ACCESS_TOKEN={}", access_token);
            found = true;
            break;
        }
    }
    
    // If not found, add it
    if !found {
        lines.push(format!("KITE_ACCESS_TOKEN={}", access_token));
    }
    
    // Write back to file
    std::fs::write(env_path, lines.join("\n"))?;
    
    Ok(())
}
