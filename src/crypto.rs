/// SRUN3000 认证加密算法
///
/// 实现以下功能（从原始 JS 逐一移植）：
/// - XXTEA 加密（改进型 Block TEA）
/// - 自定义 Base64（特殊字母表）
/// - HMAC-MD5
/// - SHA1 校验和
use hmac::{Hmac, Mac};
use md5::Md5;
use sha1::{Digest, Sha1};

type HmacMd5 = Hmac<Md5>;

const DELTA: u32 = 0x9E3779B9; // 0x86014019 | 0x183639A0
const CUSTOM_B64_ALPHA: &[u8] =
    b"LVoJPiCN2R8G90yg+hmFHuacZ1OWMnrsSTXkYpUq/3dlbfKwv6xztjI7DeBE45QA";

// ── 内部工具 ────────────────────────────────────────────────────────────────

/// 将字节串按小端序打包成 u32 数组。
/// `include_len = true` 时在末尾追加原始字节长度（与 JS `s(a, true)` 一致）。
fn bytes_to_u32_array(data: &[u8], include_len: bool) -> Vec<u32> {
    let num_words = (data.len() + 3) / 4;
    let mut v = vec![0u32; num_words];
    for (i, &b) in data.iter().enumerate() {
        v[i >> 2] |= (b as u32) << ((i & 3) * 8);
    }
    if include_len {
        v.push(data.len() as u32);
    }
    v
}

/// 将 u32 数组按小端序展开回字节串（对应 JS `l(a, false)`）。
fn u32_array_to_bytes(v: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &w in v {
        out.push((w & 0xFF) as u8);
        out.push(((w >> 8) & 0xFF) as u8);
        out.push(((w >> 16) & 0xFF) as u8);
        out.push(((w >> 24) & 0xFF) as u8);
    }
    out
}

// ── XXTEA ──────────────────────────────────────────────────────────────────

/// XXTEA 加密（原地修改），对应 JS `xEncode(str, key)` 内部逻辑。
///
/// `v` 已包含长度字段（由 `bytes_to_u32_array(..., true)` 生成）。
/// `k` 为密钥 u32 数组，不足 4 个元素时补 0。
fn xxtea_encrypt(v: &mut Vec<u32>, k: &[u32]) {
    let n = v.len() as i64 - 1;
    if n < 1 {
        return;
    }

    // 密钥补齐到 4 个字
    let mut key = [0u32; 4];
    for (i, &w) in k.iter().take(4).enumerate() {
        key[i] = w;
    }

    let n_usize = n as usize;
    let q = (6.0 + (52.0 / (n + 1) as f64)).floor() as u32;

    let mut z = v[n_usize];
    let mut d: u32 = 0;

    for _ in 0..q {
        d = d.wrapping_add(DELTA);
        let e = ((d >> 2) & 3) as usize;

        for p in 0..n_usize {
            let y = v[p + 1];
            let m = (z >> 5 ^ y << 2)
                .wrapping_add((y >> 3 ^ z << 4) ^ (d ^ y))
                .wrapping_add(key[(p & 3) ^ e] ^ z);
            v[p] = v[p].wrapping_add(m);
            z = v[p];
        }

        let y = v[0];
        let p = n_usize;
        let m = (z >> 5 ^ y << 2)
            .wrapping_add((y >> 3 ^ z << 4) ^ (d ^ y))
            .wrapping_add(key[(p & 3) ^ e] ^ z);
        v[p] = v[p].wrapping_add(m);
        z = v[p];
    }
}

// ── 自定义 Base64 ───────────────────────────────────────────────────────────

/// 使用 SRUN3000 专用字母表进行 Base64 编码（填充字符 `=`）。
fn custom_base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let n = data.len();

    for i in (0..n).step_by(3) {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < n { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < n { data[i + 2] as u32 } else { 0 };
        let chunk = (b0 << 16) | (b1 << 8) | b2;

        // 第1、2个字符始终输出（只要 i < n）
        out.push(CUSTOM_B64_ALPHA[((chunk >> 18) & 0x3F) as usize] as char);
        out.push(CUSTOM_B64_ALPHA[((chunk >> 12) & 0x3F) as usize] as char);

        if i + 1 < n {
            out.push(CUSTOM_B64_ALPHA[((chunk >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < n {
            out.push(CUSTOM_B64_ALPHA[(chunk & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }

    out
}

// ── 公开 API ────────────────────────────────────────────────────────────────

/// 计算 `{MD5}` 密码字段。
///
/// 对应 JS：`new Hashes.MD5().hex_hmac(token, undefined)`
/// 即 HMAC-MD5(key=token, data="")，与 password 无关。
pub fn compute_password_md5(token: &str) -> String {
    let mut mac = HmacMd5::new_from_slice(token.as_bytes())
        .expect("HMAC 接受任意长度密钥");
    mac.update(b""); // data 为空字符串（JS undefined → ""）
    let result = mac.finalize().into_bytes();
    format!("{{MD5}}{}", hex::encode(result))
}

/// 计算 `{SRBX1}` info 字段。
///
/// 流程：JSON → XXTEA(key=token) → 自定义 Base64
pub fn compute_data_info(username: &str, password: &str, ip: &str, token: &str) -> String {
    if token.is_empty() {
        // 与 JS xEncode("", key) 返回 "" 一致
        return "{SRBX1}".to_owned();
    }

    let info_json = serde_json::json!({
        "username": username,
        "password": password,
        "ip": ip,
        "acid": "1",
        "enc_ver": "srun_bx1"
    })
    .to_string();

    let mut v = bytes_to_u32_array(info_json.as_bytes(), true);
    let k = bytes_to_u32_array(token.as_bytes(), false);
    xxtea_encrypt(&mut v, &k);
    let raw = u32_array_to_bytes(&v);

    format!("{{SRBX1}}{}", custom_base64_encode(&raw))
}

/// 计算 SHA1 校验和。
///
/// 对应 JS：`SHA1(token+username+token+md5+token+"1"+token+ip+token+"200"+token+"1"+token+info)`
pub fn compute_checksum(
    username: &str,
    ip: &str,
    token: &str,
    data_info: &str,
    md5_hex: &str, // hex 部分，不含 {MD5} 前缀
) -> String {
    let input = format!(
        "{token}{username}{token}{md5_hex}{token}1{token}{ip}{token}200{token}1{token}{data_info}"
    );
    let hash = Sha1::digest(input.as_bytes());
    hex::encode(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bytes_to_u32_roundtrip() {
        let data = b"hello world!";
        let v = bytes_to_u32_array(data, false);
        let back = u32_array_to_bytes(&v);
        assert_eq!(&back[..data.len()], data);
    }

    #[test]
    fn test_custom_base64_known() {
        // 空输入
        assert_eq!(custom_base64_encode(b""), "");
        // 单字节：0x00 → 000000 00xxxx（后两组需要填充）
        let b = custom_base64_encode(b"\x00");
        assert_eq!(b.len(), 4);
        assert!(b.ends_with("=="));
    }

    #[test]
    fn test_hmac_md5_format() {
        let result = compute_password_md5("test_token");
        assert!(result.starts_with("{MD5}"));
        assert_eq!(result.len(), 5 + 32); // "{MD5}" + 32 hex chars
    }
}
