use anyhow::{bail, Context, Result};
use reqwest::Client;
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;
use tracing::{debug, info};

use crate::config::Settings;
use crate::crypto::{compute_checksum, compute_data_info, compute_password_md5};

/// 服务端返回的用户信息
#[derive(Debug, Clone)]
pub struct UserInfo {
    pub client_ip: String,
    pub logged_in: bool,
}

/// 认证管理器，持有 HTTP 客户端和连接参数
pub struct AuthManager {
    client: Client,
    scheme: String,
    server: String,
    pub username: String,
    pub client_ip: String,
}

impl AuthManager {
    /// 从配置初始化，同时从认证服务器探测客户端真实 IP。
    pub async fn new(settings: &Settings) -> Result<Self> {
        let client = build_client(settings)?;
        let base = ManagerBase {
            client: client.clone(),
            scheme: settings.account.scheme.clone(),
            server: settings.account.auth_server.clone(),
        };

        let info = base
            .get_user_info()
            .await
            .context("初始化时获取用户信息失败")?;
        info!("探测到客户端 IP: {}", info.client_ip);

        Ok(Self {
            client,
            scheme: settings.account.scheme.clone(),
            server: settings.account.auth_server.clone(),
            username: settings.account.username.clone(),
            client_ip: info.client_ip,
        })
    }

    fn base(&self) -> ManagerBase {
        ManagerBase {
            client: self.client.clone(),
            scheme: self.scheme.clone(),
            server: self.server.clone(),
        }
    }

    /// 查询当前在线状态
    pub async fn get_user_info(&self) -> Result<UserInfo> {
        self.base().get_user_info().await
    }

    /// 执行登录
    pub async fn login(&self, password: &str) -> Result<()> {
        // Step 1: 获取 challenge token
        let challenge = self.get_challenge().await?;
        debug!("获取到 challenge: {}", challenge);

        // Step 2: 计算加密参数
        let password_md5 = compute_password_md5(&challenge);
        let data_info = compute_data_info(&self.username, password, &self.client_ip, &challenge);
        // md5_hex = 去掉 {MD5} 前缀后的 hex 字符串
        let md5_hex = &password_md5[5..]; // skip "{MD5}"
        let checksum = compute_checksum(
            &self.username,
            &self.client_ip,
            &challenge,
            &data_info,
            md5_hex,
        );

        debug!("password_md5: {}", password_md5);
        debug!("data_info: {}", data_info);
        debug!("checksum: {}", checksum);

        // Step 3: 提交登录请求
        let mut params = HashMap::new();
        params.insert("action", "login");
        params.insert("username", &self.username);
        params.insert("password", &password_md5);
        params.insert("ac_id", "1");
        params.insert("ip", &self.client_ip);
        params.insert("info", &data_info);
        params.insert("chksum", &checksum);
        params.insert("n", "200");
        params.insert("type", "1");

        let resp = self
            .base()
            .json_query("/cgi-bin/srun_portal", &params)
            .await?;

        match resp.get("error").and_then(|v| v.as_str()) {
            Some("ok") => Ok(()),
            Some(err) => bail!("登录失败: {}", err),
            None => bail!("登录响应缺少 error 字段"),
        }
    }

    /// 执行登出
    pub async fn logout(&self) -> Result<()> {
        let mut params = HashMap::new();
        params.insert("ac_id", "1");
        params.insert("action", "logout");
        params.insert("username", &self.username);

        let resp = self
            .base()
            .json_query("/cgi-bin/srun_portal", &params)
            .await?;

        match resp.get("error").and_then(|v| v.as_str()) {
            Some("ok") => Ok(()),
            Some(err) => bail!("登出失败: {}", err),
            None => bail!("登出响应缺少 error 字段"),
        }
    }

    async fn get_challenge(&self) -> Result<String> {
        let mut params = HashMap::new();
        let username = self.username.clone();
        let ip = self.client_ip.clone();
        params.insert("username", username.as_str());
        params.insert("ip", ip.as_str());

        let resp = self
            .base()
            .json_query("/cgi-bin/get_challenge", &params)
            .await?;

        resp.get("challenge")
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned())
            .context("challenge 响应缺少 challenge 字段")
    }
}

// ── 内部基础结构 ─────────────────────────────────────────────────────────────

struct ManagerBase {
    client: Client,
    scheme: String,
    server: String,
}

impl ManagerBase {
    async fn get_user_info(&self) -> Result<UserInfo> {
        let resp = self
            .json_query("/cgi-bin/rad_user_info", &HashMap::new())
            .await?;

        let client_ip = resp
            .get("online_ip")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let logged_in = resp
            .get("error")
            .and_then(|v| v.as_str())
            .map(|s| s == "ok")
            .unwrap_or(false);

        Ok(UserInfo {
            client_ip,
            logged_in,
        })
    }

    async fn json_query(
        &self,
        path: &str,
        params: &HashMap<&str, &str>,
    ) -> Result<serde_json::Value> {
        const CALLBACK: &str = "jQuery";

        let url = format!("{}://{}{}", self.scheme, self.server, path);

        let mut query: Vec<(&str, &str)> = params.iter().map(|(&k, &v)| (k, v)).collect();
        query.push(("callback", CALLBACK));

        let resp = self
            .client
            .get(&url)
            .query(&query)
            .header("Accept", "application/json")
            .send()
            .await
            .with_context(|| format!("HTTP 请求失败: {url}"))?;

        if !resp.status().is_success() {
            bail!("HTTP 错误: {}", resp.status());
        }

        let body = resp.text().await.context("读取响应体失败")?;

        // 剥离 JSONP 包装：jQuery({...})
        let json_str = if body.starts_with(CALLBACK) {
            body.trim_start_matches(CALLBACK)
                .trim_start_matches('(')
                .trim_end_matches(')')
                .trim()
        } else {
            body.trim()
        };

        serde_json::from_str(json_str).context("解析 JSON 响应失败")
    }
}

// ── HTTP 客户端构建 ──────────────────────────────────────────────────────────

fn build_client(settings: &Settings) -> Result<Client> {
    let timeout = Duration::from_secs(settings.network.timeout as u64);
    let iface = &settings.network.interface;

    #[cfg(target_os = "linux")]
    if settings.network.strict_mode && !iface.is_empty() {
        return build_client_bound_linux(iface, timeout);
    }

    // 非严格模式：尝试绑定到网卡的第一个 IPv4 地址
    if !iface.is_empty() {
        if let Some(addr) = get_interface_ipv4(iface) {
            return Client::builder()
                .local_address(addr)
                .timeout(timeout)
                .build()
                .context("构建 HTTP 客户端失败");
        }
    }

    Client::builder()
        .timeout(timeout)
        .build()
        .context("构建 HTTP 客户端失败")
}

/// 获取指定网卡的第一个 IPv4 地址
fn get_interface_ipv4(iface_name: &str) -> Option<IpAddr> {
    if_addrs::get_if_addrs().ok()?.into_iter().find_map(|i| {
        if i.name == iface_name {
            match i.addr.ip() {
                addr @ IpAddr::V4(_) => Some(addr),
                _ => None,
            }
        } else {
            None
        }
    })
}

/// Linux 专用：通过绑定网卡 IP 地址将请求路由到指定网卡。
///
/// reqwest 0.12 不直接暴露 SO_BINDTODEVICE；此方案绑定网卡的第一个 IPv4
/// 地址，覆盖绝大多数单网卡 IP 场景。需要真正 SO_BINDTODEVICE 语义时
/// 可将此函数替换为基于 socket2 的自定义 hyper connector。
#[cfg(target_os = "linux")]
fn build_client_bound_linux(iface: &str, timeout: Duration) -> Result<Client> {
    match get_interface_ipv4(iface) {
        Some(addr) => Client::builder()
            .local_address(addr)
            .timeout(timeout)
            .build()
            .context("构建绑定网卡的 HTTP 客户端失败"),
        None => bail!("找不到网卡 {} 的 IPv4 地址", iface),
    }
}
