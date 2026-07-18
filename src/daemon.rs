use anyhow::Result;
use std::time::Duration;
use tokio::time::sleep;
use tracing::{error, info, warn};

use crate::auth::AuthManager;
use crate::config::{Settings, DETECTION_METHOD_MS};

const MS_CONNECT_URL: &str = "http://www.msftconnecttest.com/connecttest.txt";
const MS_CONNECT_EXPECTED: &str = "Microsoft Connect Test";

/// 使用认证服务器检测是否在线
async fn detect_with_auth(manager: &AuthManager) -> Result<bool> {
    let info = manager.get_user_info().await?;
    info!("当前 IP: {}", info.client_ip);
    Ok(info.logged_in)
}

/// 使用 Microsoft 连通性测试检测是否在线
async fn detect_with_ms(client: &reqwest::Client) -> Result<bool> {
    let body = client
        .get(MS_CONNECT_URL)
        .send()
        .await?
        .text()
        .await?;
    Ok(body.trim() == MS_CONNECT_EXPECTED)
}

/// 检测网络状态（根据配置选择方式）
async fn is_online(manager: &AuthManager, detection_method: &str) -> bool {
    if detection_method == DETECTION_METHOD_MS {
        // 复用 manager 内部的 client 构建一个新请求
        match reqwest::Client::builder().build() {
            Ok(c) => detect_with_ms(&c).await.unwrap_or(false),
            Err(_) => false,
        }
    } else {
        detect_with_auth(manager).await.unwrap_or(false)
    }
}

/// 带重试的登录
pub async fn login_with_retry(settings: &Settings) -> Result<()> {
    let max = settings.control.max_retry_count;
    let interval = Duration::from_secs(settings.control.retry_interval_sec as u64);

    for attempt in 1..=max {
        info!("正在登录... (第 {}/{} 次)", attempt, max);
        match try_login(settings).await {
            Ok(()) => {
                info!("登录成功");
                return Ok(());
            }
            Err(e) if attempt < max => {
                warn!("登录失败: {e}，{} 秒后重试", interval.as_secs());
                sleep(interval).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

async fn try_login(settings: &Settings) -> Result<()> {
    let manager = AuthManager::new(settings).await?;
    manager.login(&settings.account.password).await
}

/// 带重试的登出
pub async fn logout_with_retry(settings: &Settings) -> Result<()> {
    let max = settings.control.max_retry_count;
    let interval = Duration::from_secs(settings.control.retry_interval_sec as u64);

    for attempt in 1..=max {
        info!("正在登出... (第 {}/{} 次)", attempt, max);
        match try_logout(settings).await {
            Ok(()) => {
                info!("登出成功");
                return Ok(());
            }
            Err(e) if attempt < max => {
                warn!("登出失败: {e}，{} 秒后重试", interval.as_secs());
                sleep(interval).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

async fn try_logout(settings: &Settings) -> Result<()> {
    let manager = AuthManager::new(settings).await?;
    manager.logout().await
}

/// 仅在离线时登录
pub async fn login_if_offline(settings: &Settings) -> Result<()> {
    let max = settings.control.max_retry_count;
    let interval = Duration::from_secs(settings.control.retry_interval_sec as u64);
    let method = &settings.control.online_detection_method;

    // 检测阶段（带重试）
    let online = {
        let mut result = false;
        for attempt in 1..=max {
            match AuthManager::new(settings).await {
                Ok(manager) => {
                    result = is_online(&manager, method).await;
                    break;
                }
                Err(e) if attempt < max => {
                    warn!("检测失败: {e}，{} 秒后重试", interval.as_secs());
                    sleep(interval).await;
                }
                Err(e) => {
                    error!("检测失败（已达最大重试次数）: {e}");
                    break;
                }
            }
        }
        result
    };

    if online {
        info!("网络已在线，无需操作");
        Ok(())
    } else {
        info!("网络离线，开始登录");
        login_with_retry(settings).await
    }
}

/// 探测并打印服务器可见的客户端 IP
pub async fn detect_ip(settings: &Settings) -> Result<()> {
    let manager = AuthManager::new(settings).await?;
    let info = manager.get_user_info().await?;
    println!("{}", info.client_ip);
    Ok(())
}

/// 守护进程主循环（直到收到取消信号）
pub async fn run_daemon(
    settings: &Settings,
    cancel: tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    // 启动时立即尝试一次
    if let Err(e) = login_if_offline(settings).await {
        error!("初始登录失败: {e}");
    }

    let loop_interval = Duration::from_secs(settings.control.loop_interval_sec as u64);
    let mut cancel = cancel;

    loop {
        tokio::select! {
            _ = sleep(loop_interval) => {
                if let Err(e) = login_if_offline(settings).await {
                    error!("周期检测登录失败: {e}");
                }
            }
            _ = cancel.changed() => {
                info!("收到退出信号，守护进程退出");
                break;
            }
        }
    }

    Ok(())
}
