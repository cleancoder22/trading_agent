use reqwest::{Client, header::{HeaderMap, HeaderValue}};
use anyhow::{Result, Context};
use crate::config::KiteConfig;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct KiteClient {
    client: Client,
    config: KiteConfig,
    access_token: Arc<RwLock<Option<String>>>,
}

impl KiteClient {
    pub fn new(config: KiteConfig) -> Result<Self> {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .context("Failed to create HTTP client")?;

        let access_token = Arc::new(RwLock::new(config.access_token.clone()));

        Ok(Self {
            client,
            config,
            access_token,
        })
    }

    pub async fn set_access_token(&self, token: String) {
        let mut access_token = self.access_token.write().await;
        *access_token = Some(token);
    }

    async fn get_headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert("X-Kite-Version", HeaderValue::from_static("3"));
        
        let access_token = self.access_token.read().await;
        if let Some(token) = access_token.as_ref() {
            let auth_value = format!("token {}:{}", self.config.api_key, token);
            headers.insert(
                "Authorization",
                HeaderValue::from_str(&auth_value)
                    .context("Invalid authorization header")?
            );
        } else {
            return Err(anyhow::anyhow!("Access token not set. Please authenticate first."));
        }

        Ok(headers)
    }

    pub async fn get_instruments(&self, exchange: Option<&str>) -> Result<String> {
        let headers = self.get_headers().await?;
        
        let url = match exchange {
            Some(ex) => format!("https://api.kite.trade/instruments/{}", ex),
            None => "https://api.kite.trade/instruments".to_string(),
        };

        tracing::info!("Fetching instruments from: {}", url);

        let response = self.client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .context("Failed to fetch instruments")?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(anyhow::anyhow!("API Error {}: {}", status, text));
        }

        let csv_data = response.text().await
            .context("Failed to read instruments CSV")?;

        tracing::info!("Successfully fetched instruments CSV ({} bytes)", csv_data.len());
        
        Ok(csv_data)
    }
}

// Secure credential validation
impl KiteConfig {
    pub fn validate_credentials(&self) -> Result<()> {
        // Basic format validation
        if self.api_key.len() != 16 {
            return Err(anyhow::anyhow!("Kite API key should be 16 characters long"));
        }

        if !self.api_key.chars().all(|c| c.is_alphanumeric()) {
            return Err(anyhow::anyhow!("Kite API key should contain only alphanumeric characters"));
        }

        if self.api_secret.len() != 32 {
            return Err(anyhow::anyhow!("Kite API secret should be 32 characters long"));
        }

        tracing::info!("API credentials validation passed");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_key_validation() {
        let config = KiteConfig {
            api_key: "1234567890123456".to_string(), // 16 chars
            api_secret: "12345678901234567890123456789012".to_string(), // 32 chars
            access_token: None,
        };
        
        assert!(config.validate_credentials().is_ok());
    }

    #[test]
    fn test_invalid_api_key_length() {
        let config = KiteConfig {
            api_key: "short".to_string(), // Too short
            api_secret: "12345678901234567890123456789012".to_string(),
            access_token: None,
        };
        
        assert!(config.validate_credentials().is_err());
    }
}
