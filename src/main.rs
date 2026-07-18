use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

mod auth;
mod config;
mod crypto;
mod daemon;

use config::Settings;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = env!("CARGO_PKG_NAME");
const DESCRIPTION: &str = "SRUN3000 portal authentication daemon";

#[derive(Parser)]
#[command(
    name = NAME,
    version = VERSION,
    about = DESCRIPTION,
    long_about = None,
)]
struct Cli {
    /// 配置文件路径
    #[arg(short = 'c', long = "config", value_name = "FILE")]
    config: Option<PathBuf>,

    /// 不输出时间戳（适合 systemd 服务）
    #[arg(short = 'm', long = "no-timestamp")]
    no_timestamp: bool,

    /// 详细日志
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 立即强制登录一次
    #[command(name = "login", short_flag = 'f')]
    Login,

    /// 仅在离线时登录一次
    #[command(name = "try-login", short_flag = 't')]
    TryLogin,

    /// 立即登出一次
    #[command(name = "logout", short_flag = 'l')]
    Logout,

    /// 从认证服务器探测本机真实 IP（NAT 后有用）
    #[command(name = "detect-ip", short_flag = 'a')]
    DetectIp,

    /// 守护进程模式（默认，持续保活）
    #[command(name = "daemon")]
    Daemon,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    // 初始化日志
    init_tracing(cli.verbose, cli.no_timestamp);

    info!("{} v{} — {}", NAME, VERSION, DESCRIPTION);

    // 加载配置
    let config_path = match &cli.config {
        Some(p) => p.clone(),
        None => {
            // 无配置文件时引导用户生成
            eprintln!("未指定配置文件，请用 -c <path> 指定，或参考以下模板创建 config.json：");
            print_config_template();
            std::process::exit(1);
        }
    };

    let settings = match Settings::load(&config_path) {
        Ok(s) => s,
        Err(e) => {
            error!("加载配置失败: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = settings.validate() {
        error!("配置校验失败: {e}");
        std::process::exit(1);
    }

    let result = match cli.command.unwrap_or(Command::Daemon) {
        Command::Login => {
            info!("单次登录模式");
            daemon::login_with_retry(&settings).await
        }
        Command::TryLogin => {
            info!("按需登录模式");
            daemon::login_if_offline(&settings).await
        }
        Command::Logout => {
            info!("单次登出模式");
            daemon::logout_with_retry(&settings).await
        }
        Command::DetectIp => daemon::detect_ip(&settings).await,
        Command::Daemon => run_daemon_mode(&settings).await,
    };

    if let Err(e) = result {
        error!("{e}");
        std::process::exit(1);
    }
}

async fn run_daemon_mode(settings: &Settings) -> anyhow::Result<()> {
    info!(
        "守护进程模式，心跳间隔 {} 秒",
        settings.control.loop_interval_sec
    );

    let (tx, rx) = tokio::sync::watch::channel(false);

    // 监听 SIGINT / SIGTERM
    let logout_on_exit = settings.control.logout_when_exit;
    let settings_clone = settings.clone();

    tokio::spawn(async move {
        wait_for_signal().await;
        info!("收到退出信号");
        let _ = tx.send(true);

        if logout_on_exit {
            info!("退出时执行登出...");
            if let Err(e) = daemon::logout_with_retry(&settings_clone).await {
                error!("退出时登出失败: {e}");
            }
        }
    });

    daemon::run_daemon(settings, rx).await
}

/// 等待 SIGINT 或 SIGTERM
async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigint = signal(SignalKind::interrupt()).expect("注册 SIGINT 失败");
        let mut sigterm = signal(SignalKind::terminate()).expect("注册 SIGTERM 失败");
        tokio::select! {
            _ = sigint.recv() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await.expect("注册 Ctrl-C 失败");
    }
}

fn init_tracing(verbose: bool, no_timestamp: bool) {
    let filter = if verbose {
        EnvFilter::new("debug")
    } else {
        EnvFilter::new("info")
    };

    if no_timestamp {
        fmt().without_time().with_env_filter(filter).init();
    } else {
        fmt().with_env_filter(filter).init();
    }
}

fn print_config_template() {
    let template = serde_json::json!({
        "account": {
            "username": "学号",
            "password": "密码",
            "server": "101.76.193.1",
            "scheme": "http"
        },
        "network": {
            "interface": "",
            "strict": false,
            "timeout": 3,
            "max_retry_count": 3,
            "retry_interval_sec": 1
        },
        "control": {
            "max_retry_count": 3,
            "retry_interval_sec": 1,
            "loop_interval_sec": 60,
            "logout_when_exit": false,
            "online_detection_method": "auth"
        }
    });
    eprintln!("{}", serde_json::to_string_pretty(&template).unwrap());
}
