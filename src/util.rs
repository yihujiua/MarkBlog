use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 不引入 chrono：用 Hinnant 的 civil_from_days 算法把 Unix 天数换成公历日期。
/// 一次除法链即可完成，无闰年查表、无外部依赖。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

/// civil_from_days 的反函数：公历日期 -> 距 1970-01-01 的天数。
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m as i64 + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// UTC 当天日期，格式 YYYY-MM-DD
/// 解析 `utc_offset`（形如 "+08:00" / "-05:30" / "Z"），返回分钟偏移。
pub fn parse_utc_offset(s: &str) -> Result<i32, String> {
    let bad = || format!("utc_offset 非法: {:?}（形如 \"+08:00\"）", s);
    let t = s.trim();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'+') => (1, &t[1..]),
        Some(b'-') => (-1, &t[1..]),
        Some(b'Z') | Some(b'z') if t.len() == 1 => return Ok(0),
        _ => return Err(bad()),
    };
    let (h, m) = rest.split_once(':').ok_or_else(bad)?;
    let h: i32 = h.parse().map_err(|_| bad())?;
    let m: i32 = m.parse().map_err(|_| bad())?;
    if !(0..=14).contains(&h) || !(0..=59).contains(&m) {
        return Err(bad());
    }
    Ok(sign * (h * 60 + m))
}

/// 给定 UTC 纪秒与本地时区偏移，得到本地日历日。
/// 原先直接 `secs / 86_400` 取 UTC 日期，东八区 00:00–08:00 写文章会得到"昨天"。
pub fn today_at(secs: i64, offset_minutes: i32) -> String {
    let local = secs + offset_minutes as i64 * 60;
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    format!("{:04}-{:02}-{:02}", y, m, d)
}

pub fn today(offset_minutes: i32) -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    today_at(secs, offset_minutes)
}

pub fn year(offset_minutes: i32) -> String {
    today(offset_minutes)[..4].to_string()
}

/// 严格校验 `YYYY-MM-DD`，且必须是真实存在的日历日（含闰年）。
/// 前置于构建管线：非法日期不该变成一条看不出问题的排序键。
pub fn is_valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let mut v = 0u32;
        for &c in &b[r] {
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + (c - b'0') as u32;
        }
        Some(v)
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    if !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => return false,
    };
    d <= days
}

/// 把 `YYYY-MM-DD` 转成 RSS 2.0 要求的 RFC 822 日期。
/// 已有 civil 算法反推星期，无需 chrono / time 依赖。
pub fn rfc822_date(s: &str) -> Option<String> {
    if !is_valid_date(s) {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    let wd = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun",
               "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let w = (days_from_civil(y, m, d) + 4).rem_euclid(7) as usize;
    Some(format!("{}, {:02} {} {:04} 00:00:00 GMT", wd[w], d, mon[(m - 1) as usize], y))
}

/// JSON 字符串字面量（含两侧引号）。索引与校验报告都走这里，
/// 避免为了两个静态产物引入 serde_json 这第四个依赖。
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 统一 ASCII slug，全站唯一入口（文章文件名、标签、new 命令共用）。
/// 非 ASCII 字符编码为 `uXXXX`、ASCII 标点编码为 `xNN`，空白与连字符作分隔符。
/// 理由：可逆、无碰撞、零依赖、确定性，且不依赖 percent-encoding 或托管商文件系统。
pub fn ascii_slug(s: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |parts: &mut Vec<String>, cur: &mut String| {
        if !cur.is_empty() {
            parts.push(std::mem::take(cur));
        }
    };
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_whitespace() || ch == '-' || ch == '_' {
            flush(&mut parts, &mut cur);
        } else if ch.is_ascii() {
            flush(&mut parts, &mut cur);
            parts.push(format!("x{:02x}", ch as u32));
        } else {
            flush(&mut parts, &mut cur);
            parts.push(format!("u{:04x}", ch as u32));
        }
    }
    flush(&mut parts, &mut cur);
    let out = parts.join("-");
    if out.is_empty() { "item".to_string() } else { out }
}

// ---- 零依赖 SHA-256：构建指纹必须是确定性、跨工具链稳定的加密哈希 ----
// DefaultHasher(SipHash) 跨版本不稳定，不能用于 CI 判定"我部署的就是我验的"；
// 引入 sha2 又要破坏"依赖仅 3 个且都在叶子层"。手写 64 轮是唯一同时满足两者的解。
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buf: Vec<u8>,
    len: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: Vec::with_capacity(64),
            len: 0,
        }
    }

    fn compress(&mut self, block: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        let s = &mut self.state;
        s[0] = s[0].wrapping_add(a); s[1] = s[1].wrapping_add(b);
        s[2] = s[2].wrapping_add(c); s[3] = s[3].wrapping_add(d);
        s[4] = s[4].wrapping_add(e); s[5] = s[5].wrapping_add(f);
        s[6] = s[6].wrapping_add(g); s[7] = s[7].wrapping_add(h);
    }

    pub fn update(&mut self, data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        let mut i = 0;
        while i < data.len() {
            let take = (64 - self.buf.len()).min(data.len() - i);
            self.buf.extend_from_slice(&data[i..i + take]);
            i += take;
            if self.buf.len() == 64 {
                let block = std::mem::take(&mut self.buf);
                self.compress(&block);
                self.buf = Vec::with_capacity(64);
            }
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.len.wrapping_mul(8);
        // FIPS 180-4 padding: 0x80 + 0x00* 使 (len + 1 + k) % 64 == 56 + 8 字节位长
        self.buf.push(0x80);
        while self.buf.len() % 64 != 56 {
            self.buf.push(0);
        }
        self.buf.extend_from_slice(&bit_len.to_be_bytes());
        let buf = std::mem::take(&mut self.buf);
        for chunk in buf.chunks(64) {
            self.compress(chunk);
        }
        let mut out = String::with_capacity(64);
        for s in self.state {
            out.push_str(&format!("{:08x}", s));
        }
        out
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

/// 一份产物的内容指纹：按相对路径排序后流式喂入 SHA-256。
/// 排除 manifest.json 自身，避免自指导致的循环依赖。
pub fn digest_dir(root: &Path) -> Result<String, String> {
    fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|e| format!("读取 {:?} 失败: {}", dir, e))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let rel = if prefix.is_empty() { name.to_string() } else { format!("{}/{}", prefix, name) };
            if p.is_dir() {
                collect(&p, &rel, out)?;
            } else if rel != "manifest.json" {
                out.push((rel, p));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    collect(root, "", &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = Sha256::new();
    for (rel, p) in files {
        let data = fs::read(&p).map_err(|e| format!("读取 {:?} 失败: {}", p, e))?;
        h.update(rel.as_bytes());
        h.update(b"\0");
        h.update(&(data.len() as u64).to_be_bytes());
        h.update(b"\0");
        h.update(&data);
        h.update(b"\0");
    }
    Ok(h.finalize_hex())
}
