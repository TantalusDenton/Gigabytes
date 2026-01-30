use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::auth;
use crate::config::Config;

#[derive(Debug, Clone)]
pub struct ApiClient {
    client: Client,
    base_url: String,
    tokens: Arc<RwLock<Option<auth::Tokens>>>,
}

#[derive(Debug, Serialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct AuthResponse {
    pub user: User,
    #[serde(rename = "accessToken")]
    pub access_token: String,
    #[serde(rename = "refreshToken")]
    pub refresh_token: String,
    #[serde(rename = "expiresIn")]
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RefreshResponse {
    #[serde(rename = "accessToken")]
    pub access_token: String,
    #[serde(rename = "refreshToken")]
    pub refresh_token: String,
    #[serde(rename = "expiresIn")]
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct StorageCredentials {
    #[serde(rename = "mountTargetDns")]
    pub mount_target_dns: String,
    #[serde(rename = "accessPointId")]
    pub access_point_id: String,
    pub region: String,
    pub credentials: AwsCredentials,
}

#[derive(Debug, Deserialize)]
pub struct AwsCredentials {
    #[serde(rename = "accessKeyId")]
    pub access_key_id: String,
    #[serde(rename = "secretAccessKey")]
    pub secret_access_key: String,
    #[serde(rename = "sessionToken")]
    pub session_token: String,
    pub expiration: String,
}

#[derive(Debug, Deserialize)]
pub struct StorageUsage {
    #[serde(rename = "usedBytes")]
    pub used_bytes: String,
    #[serde(rename = "totalBytes")]
    pub total_bytes: String,
    #[serde(rename = "usedPercentage")]
    pub used_percentage: f64,
    #[serde(rename = "usedGB")]
    pub used_gb: f64,
    #[serde(rename = "totalGB")]
    pub total_gb: f64,
    #[serde(rename = "totalTB")]
    pub total_tb: u32,
}

#[derive(Debug, Deserialize)]
pub struct SubscriptionStatus {
    pub status: String,
    #[serde(rename = "currentPeriodEnd")]
    pub current_period_end: Option<String>,
    #[serde(rename = "cancelAtPeriodEnd")]
    pub cancel_at_period_end: bool,
}

#[derive(Debug, Deserialize)]
pub struct StorageStatus {
    pub provisioned: bool,
    pub status: String,
    #[serde(rename = "accessPointId")]
    pub access_point_id: Option<String>,
    #[serde(rename = "mountTargetDns")]
    pub mount_target_dns: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    #[serde(rename = "emailVerified")]
    pub email_verified: bool,
    pub subscription: Option<SubscriptionInfo>,
    #[serde(rename = "efsMount")]
    pub efs_mount: Option<EfsMountInfo>,
}

#[derive(Debug, Deserialize)]
pub struct SubscriptionInfo {
    pub status: String,
    #[serde(rename = "currentPeriodEnd")]
    pub current_period_end: Option<String>,
    #[serde(rename = "cancelAtPeriodEnd")]
    pub cancel_at_period_end: bool,
}

#[derive(Debug, Deserialize)]
pub struct EfsMountInfo {
    pub status: String,
    #[serde(rename = "sizeGB")]
    pub size_gb: f64,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    error: String,
}

impl ApiClient {
    pub fn new() -> Result<Self> {
        let config = Config::load()?;
        let tokens = auth::get_stored_tokens()?.map(|t| t);

        Ok(ApiClient {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()?,
            base_url: config.api_url,
            tokens: Arc::new(RwLock::new(tokens)),
        })
    }

    pub fn with_tokens(tokens: auth::Tokens) -> Result<Self> {
        let config = Config::load()?;

        Ok(ApiClient {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()?,
            base_url: config.api_url,
            tokens: Arc::new(RwLock::new(Some(tokens))),
        })
    }

    async fn get_access_token(&self) -> Result<String> {
        let tokens = self.tokens.read().await;
        let tokens = tokens.as_ref().context("Not logged in")?;

        // Check if token is about to expire (within 1 minute)
        if tokens.is_access_token_expired() {
            drop(tokens);
            return self.refresh_tokens().await;
        }

        Ok(tokens.access_token.clone())
    }

    async fn refresh_tokens(&self) -> Result<String> {
        let mut tokens = self.tokens.write().await;
        let current_tokens = tokens.as_ref().context("Not logged in")?;

        let response = self
            .client
            .post(format!("{}/api/auth/refresh", self.base_url))
            .json(&serde_json::json!({
                "refreshToken": current_tokens.refresh_token
            }))
            .send()
            .await
            .context("Failed to refresh tokens")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("Token refresh failed: {}", error.error);
        }

        let refresh_response: RefreshResponse = response.json().await?;

        let new_tokens = auth::Tokens {
            access_token: refresh_response.access_token.clone(),
            refresh_token: refresh_response.refresh_token,
            expires_at: chrono::Utc::now()
                + chrono::Duration::seconds(refresh_response.expires_in as i64),
        };

        // Store new tokens
        auth::store_tokens(&new_tokens)?;
        *tokens = Some(new_tokens);

        Ok(refresh_response.access_token)
    }

    pub async fn login(&self, email: &str, password: &str) -> Result<AuthResponse> {
        let response = self
            .client
            .post(format!("{}/api/auth/login", self.base_url))
            .json(&LoginRequest {
                email: email.to_string(),
                password: password.to_string(),
            })
            .send()
            .await
            .context("Failed to connect to server")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        let auth_response: AuthResponse = response.json().await?;

        // Store tokens
        let tokens = auth::Tokens {
            access_token: auth_response.access_token.clone(),
            refresh_token: auth_response.refresh_token.clone(),
            expires_at: chrono::Utc::now()
                + chrono::Duration::seconds(auth_response.expires_in as i64),
        };
        auth::store_tokens(&tokens)?;

        // Update client tokens
        let mut client_tokens = self.tokens.write().await;
        *client_tokens = Some(tokens);

        Ok(auth_response)
    }

    pub async fn logout(&self) -> Result<()> {
        let tokens = self.tokens.read().await;
        if let Some(tokens) = tokens.as_ref() {
            let _ = self
                .client
                .post(format!("{}/api/auth/logout", self.base_url))
                .json(&serde_json::json!({
                    "refreshToken": tokens.refresh_token
                }))
                .send()
                .await;
        }
        drop(tokens);

        // Clear stored tokens
        auth::clear_tokens()?;

        let mut client_tokens = self.tokens.write().await;
        *client_tokens = None;

        Ok(())
    }

    pub async fn get_user_profile(&self) -> Result<UserProfile> {
        let token = self.get_access_token().await?;

        let response = self
            .client
            .get(format!("{}/api/users/me", self.base_url))
            .bearer_auth(&token)
            .send()
            .await
            .context("Failed to get user profile")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        Ok(response.json().await?)
    }

    pub async fn get_storage_credentials(&self) -> Result<StorageCredentials> {
        let token = self.get_access_token().await?;

        let response = self
            .client
            .get(format!("{}/api/storage/credentials", self.base_url))
            .bearer_auth(&token)
            .send()
            .await
            .context("Failed to get storage credentials")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        Ok(response.json().await?)
    }

    pub async fn get_storage_usage(&self) -> Result<StorageUsage> {
        let token = self.get_access_token().await?;

        let response = self
            .client
            .get(format!("{}/api/storage/usage", self.base_url))
            .bearer_auth(&token)
            .send()
            .await
            .context("Failed to get storage usage")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        Ok(response.json().await?)
    }

    pub async fn get_storage_status(&self) -> Result<StorageStatus> {
        let token = self.get_access_token().await?;

        let response = self
            .client
            .get(format!("{}/api/storage/status", self.base_url))
            .bearer_auth(&token)
            .send()
            .await
            .context("Failed to get storage status")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        Ok(response.json().await?)
    }

    pub async fn get_subscription_status(&self) -> Result<SubscriptionStatus> {
        let token = self.get_access_token().await?;

        let response = self
            .client
            .get(format!("{}/api/subscriptions/status", self.base_url))
            .bearer_auth(&token)
            .send()
            .await
            .context("Failed to get subscription status")?;

        if !response.status().is_success() {
            let error: ApiError = response.json().await?;
            anyhow::bail!("{}", error.error);
        }

        Ok(response.json().await?)
    }
}

pub async fn show_usage() -> Result<()> {
    let client = ApiClient::new()?;
    let usage = client.get_storage_usage().await?;

    println!("Storage Usage:");
    println!("  Used: {:.2} GB / {} TB", usage.used_gb, usage.total_tb);
    println!("  Usage: {:.2}%", usage.used_percentage);

    Ok(())
}
