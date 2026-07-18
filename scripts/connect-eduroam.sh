#!/usr/bin/env bash
# connect-eduroam.sh — 山东大学 eduroam 一键配置脚本
#
# 认证参数来源：山东大学信息化工作办公室《Eduroam系统设置说明》
#   Security:          WPA & WPA2 Enterprise
#   Authentication:    Protected EAP (PEAP)
#   Inner auth:        MSCHAPv2
#   CA certificate:    不需要
#   用户名格式:         学号@sdu.edu.cn (济南) / @qd.sdu.edu.cn (青岛) / @wh.sdu.edu.cn (威海)
#
# 依赖：nmcli (NetworkManager)

set -euo pipefail

# ── 终端颜色 ───────────────────────────────────────────────────────────────
RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'
BLUE='\033[0;34m'; BOLD='\033[1m'; NC='\033[0m'

info()    { echo -e "${BLUE}[*]${NC} $*"; }
success() { echo -e "${GREEN}[✓]${NC} $*"; }
warn()    { echo -e "${YELLOW}[!]${NC} $*"; }
die()     { echo -e "${RED}[✗]${NC} $*" >&2; exit 1; }

# ── 依赖检查 ──────────────────────────────────────────────────────────────
check_deps() {
    command -v nmcli >/dev/null 2>&1 || \
        die "未找到 nmcli，请安装 NetworkManager：sudo pacman -S networkmanager"
}

# ── 选择校区 ──────────────────────────────────────────────────────────────
choose_campus() {
    echo -e "\n${BOLD}请选择校区：${NC}"
    echo "  1) 济南校区   (@sdu.edu.cn)"
    echo "  2) 青岛校区   (@qd.sdu.edu.cn)"
    echo "  3) 威海校区   (@wh.sdu.edu.cn)"
    echo -n "输入编号 [1-3]: "
    read -r campus_choice

    case "$campus_choice" in
        1) DOMAIN="@sdu.edu.cn"    ;;
        2) DOMAIN="@qd.sdu.edu.cn" ;;
        3) DOMAIN="@wh.sdu.edu.cn" ;;
        *) die "无效选择" ;;
    esac
}

# ── 读取凭据 ──────────────────────────────────────────────────────────────
read_credentials() {
    echo -e "\n${BOLD}输入校园网凭据${NC}（用户名不含后缀，脚本自动追加）："
    echo -n "学号/工号: "
    read -r USERNAME_RAW

    [[ -z "$USERNAME_RAW" ]] && die "用户名不能为空"

    IDENTITY="${USERNAME_RAW}${DOMAIN}"

    echo -n "密码: "
    read -rs PASSWORD
    echo  # 换行
    [[ -z "$PASSWORD" ]] && die "密码不能为空"
}

# ── 配置 eduroam 连接 ────────────────────────────────────────────────────
configure_connection() {
    local conn="eduroam"

    # 删除已有的同名连接，避免参数残留
    if nmcli con show "$conn" >/dev/null 2>&1; then
        warn "发现已有 eduroam 连接，将覆盖重建"
        nmcli con delete "$conn" >/dev/null
    fi

    info "创建 eduroam 连接（用户名: ${IDENTITY}）"

    nmcli connection add \
        type            wifi          \
        con-name        "$conn"       \
        ssid            "eduroam"     \
        wifi-sec.key-mgmt   "wpa-eap" \
        802-1x.eap          "peap"    \
        802-1x.phase2-auth  "mschapv2" \
        802-1x.identity     "$IDENTITY" \
        802-1x.password     "$PASSWORD" \
        802-1x.anonymous-identity "" \
        802-1x.system-ca-certs "no"  \
        connection.autoconnect "yes"  \
        >/dev/null

    # 清除 CA 证书要求（等价于 GUI 勾选 "No CA certificate is required"）
    nmcli connection modify "$conn" \
        802-1x.ca-cert ""           \
        802-1x.ca-cert-password ""  \
        >/dev/null 2>&1 || true

    success "连接配置完成"
}

# ── 连接 ──────────────────────────────────────────────────────────────────
connect() {
    info "正在连接 eduroam..."

    # 检测当前是否在 eduroam 信号覆盖范围
    if ! nmcli dev wifi list ssid "eduroam" 2>/dev/null | grep -q "eduroam"; then
        warn "未扫描到 eduroam 信号，连接可能失败（将仍然尝试）"
    fi

    if nmcli con up "eduroam" 2>&1; then
        success "已连接到 eduroam！"
        echo -e "\n${GREEN}IP 信息：${NC}"
        nmcli -f IP4.ADDRESS,IP6.ADDRESS con show "eduroam" 2>/dev/null || true
    else
        die "连接失败，请检查用户名/密码或确认处于覆盖范围内"
    fi
}

# ── 只更新密码（快速重连）─────────────────────────────────────────────────
update_password() {
    if ! nmcli con show "eduroam" >/dev/null 2>&1; then
        die "未找到 eduroam 连接，请先运行不带参数的脚本完成初始配置"
    fi

    echo -n "新密码: "
    read -rs PASSWORD; echo
    [[ -z "$PASSWORD" ]] && die "密码不能为空"

    nmcli con modify "eduroam" 802-1x.password "$PASSWORD"
    success "密码已更新"
    nmcli con up "eduroam" && success "重新连接成功" || die "连接失败"
}

# ── 断开并删除连接 ────────────────────────────────────────────────────────
remove_connection() {
    if nmcli con show "eduroam" >/dev/null 2>&1; then
        nmcli con down "eduroam" 2>/dev/null || true
        nmcli con delete "eduroam"
        success "eduroam 连接已删除"
    else
        warn "未找到 eduroam 连接"
    fi
}

# ── 帮助 ──────────────────────────────────────────────────────────────────
usage() {
    cat <<EOF
用法: $(basename "$0") [选项]

选项:
  (无)          交互式配置并连接 eduroam
  -u, --update  仅更新密码并重新连接
  -r, --remove  断开并删除 eduroam 连接
  -h, --help    显示此帮助

校区用户名后缀：
  济南  学号@sdu.edu.cn
  青岛  学号@qd.sdu.edu.cn
  威海  学号@wh.sdu.edu.cn
EOF
}

# ── 入口 ──────────────────────────────────────────────────────────────────
main() {
    echo -e "${BOLD}山东大学 eduroam 一键配置脚本${NC}"
    echo "────────────────────────────────"

    check_deps

    case "${1:-}" in
        -u|--update) update_password; exit 0 ;;
        -r|--remove) remove_connection; exit 0 ;;
        -h|--help)   usage; exit 0 ;;
        "")          ;;  # 正常流程
        *)           die "未知选项: $1，使用 -h 查看帮助" ;;
    esac

    choose_campus
    read_credentials
    configure_connection
    connect
}

main "$@"
