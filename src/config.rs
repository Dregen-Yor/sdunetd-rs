use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

const DEFAULT_AUTH_SERVER: &str = "101.76.193.1";
const DEFAULT_AUTH_SCHEME: &str = "http";

pub const DETECTION_METHOD_AUTH: &str = "auth";
pub const DETECTION_METHOD_MS: &str = "ms";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub password: String,
    #[serde(rename = "server")]
    pub auth_server: String,
    pub scheme: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Network {
    #[serde(default)]
    pub interface: String,
    #[serde(rename = "strict", default)]
    pub strict_mode: bool,
    #[serde(default = "default_timeout")]
    pub timeout: u32,
    #[serde(default = "default_retry_count")]
    pub max_retry_count: u32,
    #[serde(default = "default_retry_interval")]
    pub retry_interval_sec: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Control {
    #[serde(default = "default_retry_count")]
    pub max_retry_count: u32,
    #[serde(default = "default_retry_interval")]
    pub retry_interval_sec: u32,
    #[serde(default = "default_loop_interval")]
    pub loop_interval_sec: u32,
    #[serde(default)]
    pub logout_when_exit: bool,
    #[serde(default = "default_detection_method")]
    pub online_detection_method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub account: Account,
    pub network: Network,
    pub control: Control,
}

// serde default helpers
fn default_timeout() -> u32 {
    3
}
fn default_retry_count() -> u32 {
    3
}
fn default_retry_interval() -> u32 {
    1
}
fn default_loop_interval() -> u32 {
    60
}
fn default_detection_method() -> String {
    DETECTION_METHOD_AUTH.to_owned()
}

impl Default for Account {
    fn default() -> Self {
        Self {
            username: String::new(),
            password: String::new(),
            auth_server: DEFAULT_AUTH_SERVER.to_owned(),
            scheme: DEFAULT_AUTH_SCHEME.to_owned(),
        }
    }
}

impl Default for Network {
    fn default() -> Self {
        Self {
            interface: String::new(),
            strict_mode: false,
            timeout: 3,
            max_retry_count: 3,
            retry_interval_sec: 1,
        }
    }
}

impl Default for Control {
    fn default() -> Self {
        Self {
            max_retry_count: 3,
            retry_interval_sec: 1,
            loop_interval_sec: 60,
            logout_when_exit: false,
            online_detection_method: DETECTION_METHOD_AUTH.to_owned(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            account: Account::default(),
            network: Network::default(),
            control: Control::default(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("无法读取配置文件: {}", path.display()))?;
        let settings: Settings =
            serde_json::from_str(&content).with_context(|| "配置文件 JSON 解析失败")?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<()> {
        if self.account.username.is_empty() {
            anyhow::bail!("account.username 不能为空");
        }
        if self.account.password.is_empty() {
            anyhow::bail!("account.password 不能为空");
        }
        if self.account.auth_server.is_empty() {
            anyhow::bail!("account.server 不能为空");
        }
        if self.account.scheme != "http" && self.account.scheme != "https" {
            anyhow::bail!("account.scheme 必须为 http 或 https");
        }
        if self.control.loop_interval_sec == 0 {
            anyhow::bail!("control.loop_interval_sec 必须大于 0");
        }
        Ok(())
    }
}
