# sdunetd-rs

SRUN3000 门户认证守护进程的 Rust 重写版，适用于山东大学及使用相同认证系统的院校。

[![CI](https://github.com/Dregen_Yor/sdunetd-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Dregen_Yor/sdunetd-rs/actions/workflows/ci.yml)
[![Release](https://github.com/Dregen_Yor/sdunetd-rs/actions/workflows/release.yml/badge.svg)](https://github.com/Dregen_Yor/sdunetd-rs/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> 基于 [SadPencil/sdunetd](https://github.com/SadPencil/sdunetd)（Go 版本）重写，加密算法完全原生实现，无需内嵌 JS 引擎。

---

## 适用院校

| 院校 | 网络类型 | 用户名后缀 |
|------|---------|-----------|
| 山东大学（济南校区） | 有线 / 无线 | `学号@sdu.edu.cn` |
| 山东大学（青岛校区） | 有线 / 无线 | `学号@qd.sdu.edu.cn` |
| 山东大学（威海校区） | 有线 / 无线 | `学号@wh.sdu.edu.cn` |
| 中科院计算所 | 有线 / 无线 | — |

> 其他使用 SRUN3000 门户认证的机构同样适用，欢迎通过 Issue 补充。

---

## 快速开始

### 下载预编译二进制

在 [Releases](https://github.com/Dregen_Yor/sdunetd-rs/releases/latest) 页面下载对应平台的压缩包：

| 文件名 | 平台 |
|--------|------|
| `sdunetd-*-x86_64-unknown-linux-gnu.tar.gz` | Linux x64（通用） |
| `sdunetd-*-x86_64-unknown-linux-musl.tar.gz` | Linux x64（静态，Alpine/Docker） |
| `sdunetd-*-aarch64-unknown-linux-musl.tar.gz` | Linux ARM64（树莓派4等） |
| `sdunetd-*-armv7-unknown-linux-musleabihf.tar.gz` | Linux ARMv7（树莓派2/3） |
| `sdunetd-*-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon |
| `sdunetd-*-x86_64-apple-darwin.tar.gz` | macOS Intel |
| `sdunetd-*-x86_64-pc-windows-msvc.zip` | Windows x64 |

每个发行版附带 `checksums-sha256.txt`，验证方式：

```bash
sha256sum -c checksums-sha256.txt 2>&1 | grep sdunetd
```

### 配置文件

创建 `config.json`（青岛校区示例）：

```json
{
  "account": {
    "username": "202012345",
    "password": "your_password",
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
}
```

**关键字段说明：**

| 字段 | 说明 |
|------|------|
| `account.server` | 认证服务器 IP，SDU 青岛为 `101.76.193.1`，也支持 IPv6 `[2001:250:5800:11::1]` |
| `account.scheme` | `http` 或 `https`，SDU 通常为 `http` |
| `network.interface` | 绑定网卡名（如 `eth0`），空字符串表示自动选择 |
| `network.strict` | `true` 时强制使用指定网卡（仅 Linux） |
| `control.loop_interval_sec` | 守护进程心跳间隔（秒） |
| `control.online_detection_method` | 在线检测方式：`auth`（查询认证服务器）或 `ms`（访问微软连通性测试） |

### 运行

```bash
# 守护进程模式（默认，持续保活）
./sdunetd -c config.json

# 单次登录
./sdunetd -c config.json login

# 仅在离线时登录
./sdunetd -c config.json try-login

# 登出
./sdunetd -c config.json logout

# 探测 NAT 后的真实 IP
./sdunetd -c config.json detect-ip

# 无时间戳日志（适合 systemd）
./sdunetd -c config.json -m

# 详细日志
./sdunetd -c config.json -v
```

---

## 系统服务安装

### systemd（Linux）

```bash
# 1. 安装可执行文件
sudo install -m 755 sdunetd /usr/local/bin/sdunetd

# 2. 创建配置目录和文件
sudo mkdir -p /etc/sdunetd
sudo cp config.json /etc/sdunetd/config.json

# 3. 创建 service 文件
sudo tee /etc/systemd/system/sdunetd.service > /dev/null <<'EOF'
[Unit]
Description=SRUN3000 Portal Authentication Daemon
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
PrivateTmp=true
ExecStart=/usr/local/bin/sdunetd -c /etc/sdunetd/config.json -m
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
EOF

# 4. 启用并启动
sudo systemctl daemon-reload
sudo systemctl enable --now sdunetd
sudo systemctl status sdunetd
```

### OpenWRT

```bash
# 1. 上传可执行文件（根据 /proc/cpuinfo 选择对应架构）
scp sdunetd root@192.168.1.1:/usr/local/bin/sdunetd
ssh root@192.168.1.1 'chmod +x /usr/local/bin/sdunetd'

# 2. 上传配置文件
scp config.json root@192.168.1.1:/etc/sdunetd.json

# 3. 创建 init 脚本
ssh root@192.168.1.1 'cat > /etc/init.d/sdunetd' <<'EOF'
#!/bin/sh /etc/rc.common
START=60

start() {
  (/usr/local/bin/sdunetd -c /etc/sdunetd.json -m -v 2>&1 | logger -t sdunetd) &
}

stop() {
  killall sdunetd
}
EOF

ssh root@192.168.1.1 'chmod +x /etc/init.d/sdunetd && /etc/init.d/sdunetd enable && /etc/init.d/sdunetd start'
```

---

## eduroam 一键配置（Linux）

Linux 压缩包内附带 `connect-eduroam.sh`，依赖 `nmcli`（NetworkManager）：

```bash
# 首次配置（交互式选校区、输账号密码，自动连接）
./connect-eduroam.sh

# 仅更新密码并重连
./connect-eduroam.sh --update

# 删除 eduroam 连接
./connect-eduroam.sh --remove
```

认证参数：WPA2-Enterprise / PEAP / MSCHAPv2，无需 CA 证书。

---

## 从源码编译

需要 Rust 1.75+：

```bash
git clone https://github.com/Dregen_Yor/sdunetd-rs
cd sdunetd-rs
cargo build --release
# 产物路径：target/release/sdunetd
```

交叉编译（以 ARM64 musl 为例）：

```bash
cargo install cross
cross build --release --target aarch64-unknown-linux-musl
```

---

## 与原版对比

| 特性 | sdunetd (Go) | sdunetd-rs (Rust) |
|------|-------------|-------------------|
| 运行时依赖 | Go runtime | 无（静态链接可选） |
| 加密实现 | 内嵌 JS 引擎（otto） | 原生 Rust 实现 |
| 内存占用 | ~10 MB | ~3 MB |
| 配置格式 | JSON | JSON（完全兼容） |
| Linux 网卡绑定 | SO_BINDTODEVICE | 绑定网卡 IP |
| musl 静态构建 | ✓ | ✓ |
| Windows | ✓ | ✓ |
| macOS | ✓ | ✓ |
| systemd 支持 | ✓ | ✓ |
| OpenWRT 支持 | ✓ | ✓ |
| eduroam 脚本 | — | ✓ |

---

## 许可证

[MIT](LICENSE) — 基于 [SadPencil/sdunetd](https://github.com/SadPencil/sdunetd) 重写，保留原始版权声明。
