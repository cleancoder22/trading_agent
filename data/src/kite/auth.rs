use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use anyhow::{Result, Context};
use std::collections::HashMap;

#[derive(Debug, Serialize)]
pub struct TokenRequest {
    pub api_key: String,
    pub request_token: String,
    pub checksum: String,
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub status: String,
    pub data: Option<UserSession>,
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserSession {
    pub user_id: String,
    pub user_name: String,
    pub user_shortname: String,
    pub email: String,
    pub user_type: String,
    pub broker: String,
    pub exchanges: Vec<String>,
    pub products: Vec<String>,
    pub order_types: Vec<String>,
    pub api_key: String,
    pub access_token: String,
    pub public_token: String,
    pub refresh_token: Option<String>,
    pub login_time: String,
    pub avatar_url: Option<String>,
    pub meta: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct KiteApiResponse<T> {
    pub status: String,
    pub data: T,
    pub error_type: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct UserProfile {
    pub user_id: String,
    pub user_name: String,
    pub user_shortname: String,
    pub email: String,
    pub user_type: String,
    pub broker: String,
    pub exchanges: Vec<String>,
    pub products: Vec<String>,
    pub order_types: Vec<String>,
    pub avatar_url: Option<String>,
}

pub struct KiteAuth {
    client: Client,
    api_key: String,
    api_secret: String,
    base_url: String,
}

impl KiteAuth {
    pub fn new(api_key: &str, api_secret: &str) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            api_key: api_key.to_string(),
            api_secret: api_secret.to_string(),
            base_url: "https://api.kite.trade".to_string(),
        }
    }

    /// Generate the login URL for user authentication
    pub fn get_login_url(&self, redirect_params: Option<&str>) -> String {
        let mut url = format!(
            "https://kite.zerodha.com/connect/login?v=3&api_key={}",
            self.api_key
        );
        
        if let Some(params) = redirect_params {
            url.push_str(&format!("&redirect_params={}", urlencoding::encode(params)));
        }
        
        url
    }

    /// Generate checksum for token exchange
    pub fn generate_checksum(&self, request_token: &str) -> String {
        let data = format!("{}{}{}", self.api_key, request_token, self.api_secret);
        let mut hasher = Sha256::new();
        hasher.update(data.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Exchange request_token for access_token
    pub async fn get_access_token(&self, request_token: &str) -> Result<UserSession> {
        let checksum = self.generate_checksum(request_token);

        tracing::info!("Exchanging request token for access token");
        
        let response = self.client
            .post("https://api.kite.trade/session/token")
            .header("X-Kite-Version", "3")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(format!(
                "api_key={}&request_token={}&checksum={}",
                urlencoding::encode(&self.api_key),
                urlencoding::encode(request_token),
                urlencoding::encode(&checksum)
            ))
            .send()
            .await
            .context("Failed to exchange token")?;

        let status = response.status();
        let response_text = response.text().await?;

        if !status.is_success() {
            return Err(anyhow::anyhow!("Token exchange failed: {} - {}", status, response_text));
        }

        let token_response: TokenResponse = serde_json::from_str(&response_text)
            .context("Failed to parse token response")?;

        match token_response.status.as_str() {
            "success" => {
                let user_session = token_response.data
                    .ok_or_else(|| anyhow::anyhow!("No data in successful response"))?;
                
                tracing::info!("Successfully obtained access token for user: {}", user_session.user_id);
                Ok(user_session)
            }
            _ => {
                Err(anyhow::anyhow!(
                    "Authentication failed: {}", 
                    token_response.message.unwrap_or("Unknown error".to_string())
                ))
            }
        }
    }

    /// Validate an existing access token by fetching user profile
    pub async fn validate_access_token(&self, access_token: &str) -> Result<bool> {
        let auth_header = format!("token {}:{}", self.api_key, access_token);
        
        tracing::info!("Validating token: {}...", &access_token[..8]);
        
        let response = self.client
            .get("https://api.kite.trade/user/profile")
            .header("X-Kite-Version", "3")
            .header("Authorization", auth_header)
            .send()
            .await
            .context("Failed to validate access token")?;

        let is_valid = response.status().is_success();
        tracing::info!("Token validation result: {} (status: {})", is_valid, response.status());
        
        if !is_valid {
            let error_body = response.text().await.unwrap_or_default();
            tracing::warn!("Token validation failed with response: {}", error_body);
        }

        Ok(is_valid)
    }

    /// Logout and invalidate access token
    pub async fn logout(&self, access_token: &str) -> Result<()> {
        let url = format!(
            "https://api.kite.trade/session/token?api_key={}&access_token={}", 
            self.api_key, access_token
        );

        let response = self.client
            .delete(&url)
            .header("X-Kite-Version", "3")
            .send()
            .await
            .context("Failed to logout")?;

        if response.status().is_success() {
            tracing::info!("Successfully logged out");
            Ok(())
        } else {
            Err(anyhow::anyhow!("Logout failed: {}", response.status()))
        }
    }

    /// Get user profile information
    pub async fn get_user_profile(&self, access_token: &str) -> anyhow::Result<UserProfile> {
        let url = format!("{}/user/profile", self.base_url);
        
        let response = self.client
            .get(&url)
            .header("X-Kite-Version", "3")
            .header("Authorization", format!("token {}:{}", self.api_key, access_token))
            .send()
            .await?;
            
        if response.status().is_success() {
            let api_response: KiteApiResponse<UserProfile> = response.json().await?;
            if api_response.status == "success" {
                Ok(api_response.data)
            } else {
                Err(anyhow::anyhow!("API error: {}", api_response.error_type.unwrap_or_default()))
            }
        } else {
            Err(anyhow::anyhow!("HTTP error: {}", response.status()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_checksum_generation() {
        let auth = KiteAuth::new(
            "test_api_key",
            "test_api_secret"
        );
        
        let checksum = auth.generate_checksum("test_request_token");
        
        // The checksum should be a 64-character hex string (SHA256)
        assert_eq!(checksum.len(), 64);
        assert!(checksum.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_login_url_generation() {
        let auth = KiteAuth::new(
            "test_api_key",
            "test_api_secret"
        );
        
        let url = auth.get_login_url(None);
        assert!(url.contains("kite.zerodha.com"));
        assert!(url.contains("test_api_key"));
        
        let url_with_params = auth.get_login_url(Some("param1=value1&param2=value2"));
        assert!(url_with_params.contains("redirect_params="));
    }
}
