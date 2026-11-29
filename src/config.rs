use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const CONFIG_FILE: &str = "config.json";
pub const DEFAULT_PASSWORD: &str = "1234";

#[derive(Clone, Debug, PartialEq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Hotkey {
    pub fn fixed_escape() -> Hotkey {
        Hotkey {
            ctrl: true,
            alt: true,
            shift: true,
            key: "Q".to_string(),
        }
    }

    pub fn modifier_count(&self) -> u32 {
        self.ctrl as u32 + self.alt as u32 + self.shift as u32
    }

    pub fn valid(&self) -> bool {
        self.modifier_count() >= 2 && key_to_vk(&self.key).is_some()
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(&self.key);
        parts.join(" + ")
    }


}

pub fn key_to_vk(key: &str) -> Option<u32> {
    let k = key.trim().to_ascii_uppercase();
    if k.len() == 1 {
        let c = k.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(rest) = k.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x70 + n - 1);
            }
        }
    }
    match k.as_str() {
        "SPACE" => Some(0x20),
        "TAB" => Some(0x09),
        "ENTER" => Some(0x0D),
        _ => None,
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
        i += 2;
    }
    Some(out)
}

pub fn hash_password(salt_hex: &str, password: &str) -> String {
    let mut hasher = Sha256::new();
    if let Some(salt) = hex_decode(salt_hex) {
        hasher.update(&salt);
    } else {
        hasher.update(salt_hex.as_bytes());
    }
    hasher.update(password.as_bytes());
    hex_encode(&hasher.finalize())
}

pub fn new_salt() -> String {
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut h = Sha256::new();
        h.update(now.to_le_bytes());
        let rs = RandomState::new();
        let mut hasher = rs.build_hasher();
        hasher.write_u128(now);
        hasher.write_u32(std::process::id());
        h.update(hasher.finish().to_le_bytes());
        let digest = h.finalize();
        out.push_str(&hex_encode(&digest[..8]));
    }
    out
}

#[derive(Clone, Debug)]
pub struct Config {
    pub username: String,
    pub salt: String,
    pub password_hash: String,
    pub wallpaper: String,
    pub avatar: String,
    pub avatar_offset_x: f32,
    pub avatar_offset_y: f32,
    pub avatar_zoom: f32,
    pub hint: String,
    pub max_attempts: u32,
    pub cooldown_seconds: u32,
    pub awake_timeout_seconds: u32,
    pub show_escape_hint: bool,
    pub clock_24h: bool,
    pub fade_ms: u32,
    pub hotkey: Hotkey,
    pub primary_only: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            username: "Cindy".to_string(),
            salt: String::new(),
            password_hash: String::new(),
            wallpaper: "assets\\sample-wallpaper.jpg".to_string(),
            avatar: String::new(),
            avatar_offset_x: 0.0,
            avatar_offset_y: 0.0,
            avatar_zoom: 1.0,
            // 防窥默认：密码框下方不留任何提示。默认把密码印在屏幕上等于把答案交给路人。
            hint: String::new(),
            max_attempts: 5,
            cooldown_seconds: 20,
            awake_timeout_seconds: 15,
            // 防窥默认：不在屏幕上暴露逃生快捷键。真实按键方式写在 README 里就够了。
            show_escape_hint: false,
            clock_24h: true,
            fade_ms: 420,
            hotkey: Hotkey::fixed_escape(),
            primary_only: false,
        }
    }
}

impl Config {
    pub fn with_password(password: &str) -> Config {
        let mut cfg = Config::default();
        cfg.set_password(password);
        cfg
    }

    pub fn set_password(&mut self, password: &str) {
        self.salt = new_salt();
        self.password_hash = hash_password(&self.salt, password);
    }

    pub fn verify_password(&self, input: &str) -> bool {
        if self.password_hash.is_empty() {
            return false;
        }
        let want = self.password_hash.to_ascii_lowercase();
        let got = hash_password(&self.salt, input);
        if want.len() != got.len() {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in want.as_bytes().iter().zip(got.as_bytes()) {
            diff |= a ^ b;
        }
        diff == 0
    }

    pub fn wallpaper_path(&self, exe_dir: &Path) -> Option<PathBuf> {
        let raw = self.wallpaper.trim();
        if raw.is_empty() {
            return None;
        }
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            Some(p)
        } else {
            Some(exe_dir.join(p))
        }
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"version\": 2,\n  \"username\": \"{}\",\n  \"salt\": \"{}\",\n  \"passwordHash\": \"{}\",\n  \"wallpaper\": \"{}\",\n  \"avatar\": \"{}\",\n  \"avatarOffsetX\": {},\n  \"avatarOffsetY\": {},\n  \"avatarZoom\": {},\n  \"hint\": \"{}\",\n  \"maxAttempts\": {},\n  \"cooldownSeconds\": {},\n  \"awakeTimeoutSeconds\": {},\n  \"showEscapeHint\": {},\n  \"clock24h\": {},\n  \"fadeMs\": {},\n  \"primaryOnly\": {},\n  \"hotkey\": {{ \"ctrl\": {}, \"alt\": {}, \"shift\": {}, \"key\": \"{}\" }}\n}}\n",
            json::escape(&self.username),
            json::escape(&self.salt),
            json::escape(&self.password_hash),
            json::escape(&self.wallpaper),
            json::escape(&self.avatar),
            self.avatar_offset_x,
            self.avatar_offset_y,
            self.avatar_zoom,
            json::escape(&self.hint),
            self.max_attempts,
            self.cooldown_seconds,
            self.awake_timeout_seconds,
            self.show_escape_hint,
            self.clock_24h,
            self.fade_ms,
            self.primary_only,
            self.hotkey.ctrl,
            self.hotkey.alt,
            self.hotkey.shift,
            json::escape(&self.hotkey.key)
        )
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        fs::write(dir.join(CONFIG_FILE), self.to_json())
    }

    pub fn load(dir: &Path) -> Loaded {
        let path = dir.join(CONFIG_FILE);
        if !path.exists() {
            let cfg = Config::with_password(DEFAULT_PASSWORD);
            let _ = cfg.save(dir);
            return Loaded {
                config: cfg,
                notice: Some("未找到 config.json，已生成默认配置".to_string()),
            };
        }

        let text = match fs::read(&path).ok().and_then(|b| String::from_utf8(b).ok()) {
            Some(t) => t,
            None => return Loaded::fallback("config.json 读取失败或编码异常，已使用内置默认设置"),
        };

        let root = match json::parse(&text) {
            Ok(v) => v,
            Err(_) => return Loaded::fallback("config.json 不是合法 JSON，已使用内置默认设置"),
        };

        let d = Config::default();
        let mut notices: Vec<String> = Vec::new();
        let mut bad_type = false;

        let mut cfg = Config::default();

        cfg.username = match root.get("username") {
            Some(v) => match v.as_str() {
                Some(s) if !s.trim().is_empty() => s.to_string(),
                Some(_) => d.username.clone(),
                None => {
                    bad_type = true;
                    d.username.clone()
                }
            },
            None => d.username.clone(),
        };
        cfg.salt = root.get("salt").and_then(|v| v.as_str()).unwrap_or("").to_string();
        cfg.password_hash = root
            .get("passwordHash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        cfg.wallpaper = match root.get("wallpaper") {
            Some(v) => match v.as_str() {
                Some(s) => s.to_string(),
                None => {
                    bad_type = true;
                    d.wallpaper.clone()
                }
            },
            None => d.wallpaper.clone(),
        };
        cfg.avatar = match root.get("avatar") {
            Some(v) => match v.as_str() {
                Some(s) => s.to_string(),
                None => {
                    bad_type = true;
                    String::new()
                }
            },
            None => String::new(),
        };
        cfg.avatar_offset_x = pick_f32(&root, "avatarOffsetX", 0.0, &mut bad_type).clamp(-1.0, 1.0);
        cfg.avatar_offset_y = pick_f32(&root, "avatarOffsetY", 0.0, &mut bad_type).clamp(-1.0, 1.0);
        cfg.avatar_zoom = pick_f32(&root, "avatarZoom", 1.0, &mut bad_type).clamp(1.0, 8.0);
        cfg.hint = match root.get("hint") {
            Some(v) => match v.as_str() {
                Some(s) => s.to_string(),
                None => {
                    bad_type = true;
                    d.hint.clone()
                }
            },
            None => d.hint.clone(),
        };
        cfg.max_attempts = pick_u32(&root, "maxAttempts", d.max_attempts, &mut bad_type).min(50);
        cfg.cooldown_seconds =
            pick_u32(&root, "cooldownSeconds", d.cooldown_seconds, &mut bad_type).min(3600);
        cfg.awake_timeout_seconds = pick_u32(
            &root,
            "awakeTimeoutSeconds",
            d.awake_timeout_seconds,
            &mut bad_type,
        )
        .min(3600);
        cfg.show_escape_hint = pick_bool(&root, "showEscapeHint", d.show_escape_hint, &mut bad_type);
        cfg.clock_24h = pick_bool(&root, "clock24h", d.clock_24h, &mut bad_type);
        cfg.fade_ms = pick_u32(&root, "fadeMs", d.fade_ms, &mut bad_type).clamp(80, 3000);
        cfg.primary_only = pick_bool(&root, "primaryOnly", d.primary_only, &mut bad_type);

        if let Some(hk) = root.get("hotkey") {
            let parsed = Hotkey {
                ctrl: hk.get("ctrl").and_then(|v| v.as_bool()).unwrap_or(false),
                alt: hk.get("alt").and_then(|v| v.as_bool()).unwrap_or(false),
                shift: hk.get("shift").and_then(|v| v.as_bool()).unwrap_or(false),
                key: hk
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_uppercase(),
            };
            if parsed.valid() {
                cfg.hotkey = parsed;
            } else {
                notices.push("快捷键配置不合法，已改用默认 Ctrl + Alt + Shift + Q".to_string());
                cfg.hotkey = d.hotkey.clone();
            }
        }

        if cfg.password_hash.trim().is_empty() {
            let legacy = root.get("password").and_then(|v| v.as_str()).unwrap_or("");
            if !legacy.is_empty() {
                cfg.set_password(legacy);
                let _ = cfg.save(dir);
                notices.push("已把旧版明文密码转换为 SHA-256 哈希（明文不再保存）".to_string());
            } else {
                cfg.set_password(DEFAULT_PASSWORD);
                let _ = cfg.save(dir);
                notices.push("config.json 里没有可用密码，已改用默认密码（见 README）".to_string());
            }
        } else if hex_decode(&cfg.password_hash).map(|b| b.len() != 32).unwrap_or(true) {
            cfg.set_password(DEFAULT_PASSWORD);
            let _ = cfg.save(dir);
            notices.push("passwordHash 不是合法的 SHA-256 十六进制串，已重置为默认密码（见 README）".to_string());
        }

        if bad_type {
            notices.push("config.json 里有字段类型不正确，已对相关字段使用默认值".to_string());
        }

        Loaded {
            config: cfg,
            notice: if notices.is_empty() {
                None
            } else {
                Some(notices.join("；"))
            },
        }
    }
}

pub struct Loaded {
    pub config: Config,
    pub notice: Option<String>,
}

impl Loaded {
    fn fallback(msg: &str) -> Loaded {
        Loaded {
            config: Config::with_password(DEFAULT_PASSWORD),
            notice: Some(msg.to_string()),
        }
    }
}

fn pick_u32(root: &json::Value, key: &str, default: u32, bad: &mut bool) -> u32 {
    match root.get(key) {
        Some(v) => match v.as_u32() {
            Some(n) => n,
            None => {
                *bad = true;
                default
            }
        },
        None => default,
    }
}

fn pick_f32(root: &json::Value, key: &str, default: f32, bad: &mut bool) -> f32 {
    match root.get(key) {
        Some(v) => match v.as_f64() {
            Some(n) => n as f32,
            None => {
                *bad = true;
                default
            }
        },
        None => default,
    }
}

fn pick_bool(root: &json::Value, key: &str, default: bool, bad: &mut bool) -> bool {
    match root.get(key) {
        Some(v) => match v.as_bool() {
            Some(b) => b,
            None => {
                *bad = true;
                default
            }
        },
        None => default,
    }
}

pub mod json {
    #[derive(Debug, Clone)]
    #[allow(dead_code)]
    pub enum Value {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Value>),
        Obj(Vec<(String, Value)>),
    }

    impl Value {
        pub fn get(&self, key: &str) -> Option<&Value> {
            match self {
                Value::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }

        pub fn as_str(&self) -> Option<&str> {
            match self {
                Value::Str(s) => Some(s.as_str()),
                _ => None,
            }
        }

        pub fn as_f64(&self) -> Option<f64> {
            match self {
                Value::Num(n) => Some(*n),
                _ => None,
            }
        }

        pub fn as_u32(&self) -> Option<u32> {
            match self {
                Value::Num(n) if *n >= 0.0 && *n <= u32::MAX as f64 => Some(*n as u32),
                _ => None,
            }
        }

        pub fn as_bool(&self) -> Option<bool> {
            match self {
                Value::Bool(b) => Some(*b),
                _ => None,
            }
        }
    }

    pub fn escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out
    }

    struct Parser<'a> {
        src: &'a [char],
        pos: usize,
    }

    pub fn parse(text: &str) -> Result<Value, String> {
        let chars: Vec<char> = text.trim_start_matches('\u{feff}').chars().collect();
        let mut p = Parser { src: &chars, pos: 0 };
        p.skip_ws();
        let v = p.value()?;
        p.skip_ws();
        if p.pos != p.src.len() {
            return Err("trailing characters".to_string());
        }
        Ok(v)
    }

    impl<'a> Parser<'a> {
        fn peek(&self) -> Option<char> {
            self.src.get(self.pos).copied()
        }

        fn skip_ws(&mut self) {
            while let Some(c) = self.peek() {
                if c == ' ' || c == '\t' || c == '\r' || c == '\n' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        fn expect(&mut self, c: char) -> Result<(), String> {
            if self.peek() == Some(c) {
                self.pos += 1;
                Ok(())
            } else {
                Err(format!("expected '{}'", c))
            }
        }

        fn value(&mut self) -> Result<Value, String> {
            match self.peek() {
                Some('"') => Ok(Value::Str(self.string()?)),
                Some('{') => self.object(),
                Some('[') => self.array(),
                Some('t') => {
                    self.literal("true")?;
                    Ok(Value::Bool(true))
                }
                Some('f') => {
                    self.literal("false")?;
                    Ok(Value::Bool(false))
                }
                Some('n') => {
                    self.literal("null")?;
                    Ok(Value::Null)
                }
                Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
                _ => Err("unexpected value".to_string()),
            }
        }

        fn literal(&mut self, word: &str) -> Result<(), String> {
            for c in word.chars() {
                if self.peek() != Some(c) {
                    return Err(format!("expected '{}'", word));
                }
                self.pos += 1;
            }
            Ok(())
        }

        fn string(&mut self) -> Result<String, String> {
            self.expect('"')?;
            let mut out = String::new();
            loop {
                let c = self.peek().ok_or_else(|| "unterminated string".to_string())?;
                self.pos += 1;
                match c {
                    '"' => break,
                    '\\' => {
                        let e = self.peek().ok_or_else(|| "bad escape".to_string())?;
                        self.pos += 1;
                        match e {
                            '"' => out.push('"'),
                            '\\' => out.push('\\'),
                            '/' => out.push('/'),
                            'b' => out.push('\u{0008}'),
                            'f' => out.push('\u{000c}'),
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            'u' => {
                                let mut code = 0u32;
                                for _ in 0..4 {
                                    let h = self.peek().ok_or_else(|| "bad \\u escape".to_string())?;
                                    self.pos += 1;
                                    let d = h
                                        .to_digit(16)
                                        .ok_or_else(|| "bad \\u escape".to_string())?;
                                    code = code * 16 + d;
                                }
                                if let Some(ch) = char::from_u32(code) {
                                    out.push(ch);
                                }
                            }
                            _ => return Err("bad escape".to_string()),
                        }
                    }
                    c => out.push(c),
                }
            }
            Ok(out)
        }

        fn number(&mut self) -> Result<Value, String> {
            let start = self.pos;
            if self.peek() == Some('-') {
                self.pos += 1;
            }
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let s: String = self.src[start..self.pos].iter().collect();
            s.parse::<f64>()
                .map(Value::Num)
                .map_err(|_| "bad number".to_string())
        }

        fn array(&mut self) -> Result<Value, String> {
            self.expect('[')?;
            let mut items = Vec::new();
            self.skip_ws();
            if self.peek() == Some(']') {
                self.pos += 1;
                return Ok(Value::Arr(items));
            }
            loop {
                self.skip_ws();
                items.push(self.value()?);
                self.skip_ws();
                match self.peek() {
                    Some(',') => {
                        self.pos += 1;
                    }
                    Some(']') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err("bad array".to_string()),
                }
            }
            Ok(Value::Arr(items))
        }

        fn object(&mut self) -> Result<Value, String> {
            self.expect('{')?;
            let mut items: Vec<(String, Value)> = Vec::new();
            self.skip_ws();
            if self.peek() == Some('}') {
                self.pos += 1;
                return Ok(Value::Obj(items));
            }
            loop {
                self.skip_ws();
                let key = self.string()?;
                self.skip_ws();
                self.expect(':')?;
                self.skip_ws();
                let val = self.value()?;
                items.push((key, val));
                self.skip_ws();
                match self.peek() {
                    Some(',') => {
                        self.pos += 1;
                    }
                    Some('}') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err("bad object".to_string()),
                }
            }
            Ok(Value::Obj(items))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir()
            .join("ohmy-lockscreen-tests")
            .join(format!("{}-{}-{}", tag, std::process::id(), nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sha256_matches_reference() {
        assert_eq!(
            hash_password("", "1234"),
            "03ac674216f3e15c761ee1a5e255f067953623c8b388b4459e13f978d7c846f4"
        );
    }

    #[test]
    fn missing_config_creates_default() {
        let dir = tmp("missing");
        assert!(!dir.join(CONFIG_FILE).exists());
        let loaded = Config::load(&dir);
        assert!(loaded.notice.is_some());
        assert!(dir.join(CONFIG_FILE).exists());
        assert!(loaded.config.verify_password("1234"));
        assert!(!loaded.config.verify_password("0000"));
        assert_eq!(loaded.config.password_hash.len(), 64);
        assert_eq!(loaded.config.salt.len(), 32);
    }

    #[test]
    fn corrupt_json_falls_back() {
        let cases = [
            "{ \"username\": ",
            "not json at all",
            "{ \"username\": \"x\", }",
            "{\"username\": \"x\"} trailing",
        ];
        for (i, text) in cases.iter().enumerate() {
            let dir = tmp(&format!("corrupt-{}", i));
            fs::write(dir.join(CONFIG_FILE), text).unwrap();
            let loaded = Config::load(&dir);
            assert!(loaded.notice.is_some(), "case {} should warn", i);
            assert!(loaded.config.verify_password("1234"), "case {}", i);
        }
    }

    #[test]
    fn empty_hash_uses_default_password() {
        let dir = tmp("empty-hash");
        fs::write(
            dir.join(CONFIG_FILE),
            "{ \"passwordHash\": \"\", \"salt\": \"\" }",
        )
        .unwrap();
        let loaded = Config::load(&dir);
        assert!(loaded.notice.is_some());
        assert!(loaded.config.verify_password("1234"));
    }

    #[test]
    fn wrong_types_use_defaults() {
        let dir = tmp("types");
        fs::write(
            dir.join(CONFIG_FILE),
            "{ \"username\": 123, \"maxAttempts\": \"many\", \"clock24h\": \"yes\", \"fadeMs\": {}, \"hotkey\": 7 }",
        )
        .unwrap();
        let loaded = Config::load(&dir);
        assert_eq!(loaded.config.username, "Cindy");
        assert_eq!(loaded.config.max_attempts, 5);
        assert!(loaded.config.clock_24h);
        assert_eq!(loaded.config.fade_ms, 420);
        assert!(loaded.config.verify_password("1234"));
        assert!(loaded.notice.unwrap().contains("类型"));
    }

    #[test]
    fn escaping_roundtrip() {
        let dir = tmp("escape");
        let pw = "p\\a\"s\ns";
        let mut cfg = Config::with_password(pw);
        cfg.wallpaper = "C:\\图片\\壁 纸 1.jpg".to_string();
        cfg.hint = "引号\"和反斜杠\\都要没事".to_string();
        cfg.save(&dir).unwrap();

        let loaded = Config::load(&dir);
        assert!(loaded.notice.is_none());
        assert!(loaded.config.verify_password(pw));
        assert_eq!(loaded.config.wallpaper, "C:\\图片\\壁 纸 1.jpg");
        assert_eq!(loaded.config.hint, "引号\"和反斜杠\\都要没事");
    }

    #[test]
    fn legacy_plaintext_is_migrated() {
        let dir = tmp("legacy");
        fs::write(
            dir.join(CONFIG_FILE),
            "{ \"password\": \"secret\", \"username\": \"Bob\" }",
        )
        .unwrap();
        let loaded = Config::load(&dir);
        assert!(loaded.notice.unwrap().contains("明文"));
        assert!(loaded.config.verify_password("secret"));
        assert!(!loaded.config.verify_password("wrong"));

        let saved = fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert!(saved.contains("passwordHash"));
        assert!(!saved.contains("secret"));
        assert!(!saved.contains("\"password\""));
    }

    #[test]
    fn invalid_hotkey_falls_back() {
        let dir = tmp("hotkey");
        fs::write(
            dir.join(CONFIG_FILE),
            "{ \"hotkey\": { \"ctrl\": true, \"alt\": false, \"shift\": false, \"key\": \"K\" } }",
        )
        .unwrap();
        let loaded = Config::load(&dir);
        assert_eq!(loaded.config.hotkey, Hotkey::fixed_escape());
        assert!(loaded.notice.unwrap().contains("快捷键"));
    }
}
