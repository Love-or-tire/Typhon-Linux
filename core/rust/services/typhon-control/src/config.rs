use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use sha2::{Sha256, Digest};

const CONFIG_FILE: &str = ".typhon-control.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub device_token: String,
    pub device_id: String,
    #[serde(default)]
    pub wol_mac: Option<String>,
}

impl Config {
    pub async fn load_or_create() -> anyhow::Result<Self> {
        let config_path = dirs::home_dir()
            .ok_or_else(|| anyhow::anyhow!("Cannot find home directory"))?
            .join(CONFIG_FILE);

        if config_path.exists() {
            let content = tokio::fs::read_to_string(&config_path).await?;
            let config: Config = serde_json::from_str(&content)?;
            tracing::info!("Loaded config from {}", config_path.display());
            Ok(config)
        } else {
            let config = Config::generate();
            let json = serde_json::to_string_pretty(&config)?;
            tokio::fs::write(&config_path, json).await?;
            tracing::info!("Created config at {}", config_path.display());
            Ok(config)
        }
    }

    fn generate() -> Self {
        let device_id = format!("typhon-{}", uuid::Uuid::new_v4());
        let token = Self::generate_token(&device_id);

        Self {
            device_token: token,
            device_id,
            wol_mac: None,
        }
    }

    fn generate_token(device_id: &str) -> String {
        let random_bytes = uuid::Uuid::new_v4().as_bytes().to_vec();
        let mut hasher = Sha256::new();
        hasher.update(device_id.as_bytes());
        hasher.update(&random_bytes);
        format!("tk_{}", hex::encode(hasher.finalize())[..32].to_string())
    }
}
