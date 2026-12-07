//! What Wren remembers about the phone link: `<app_data>/remote.json`, readable
//! only by this user (0600). It holds Wren's own secrets for the link (its
//! keys for the relay, the link and push, and the authenticator secret); the user chose a private file
//! over the keychain, which would ask for the Mac password after every update
//! of an ad-hoc signed app. The CLIs' logins are never here.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::crypto::{b64, new_secret, public_raw, room_for, secret_key, unb64};
use super::push::Subscription;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The phone's public key (base64url, 65 bytes).
    pub key: String,
    /// ms
    pub added_at: u64,
    pub last_seen: u64,
    #[serde(default)]
    pub push: Option<Subscription>,
    /// Kinds of push the phone wants ("approval", "question", "done", "problems").
    #[serde(default)]
    pub push_kinds: Vec<String>,
    /// Paired while the authenticator code was on, and the code wasn't typed yet.
    #[serde(default)]
    pub needs_code: bool,
    /// Face ID / fingerprint: the phone's passkey for the relay's site.
    #[serde(default)]
    pub passkey: Option<Passkey>,
    /// The phone was offered Face ID once (set up or "Not now").
    #[serde(default)]
    pub face_offered: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Passkey {
    /// Credential id (base64url).
    pub id: String,
    /// Raw P-256 public key (base64url, 65 bytes).
    pub key: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Totp {
    /// The authenticator app's secret (base64url, 20 bytes).
    pub secret: String,
    /// The last 30-second step a code was used for (codes can't be used twice).
    #[serde(default)]
    pub used: u64,
}

/// The relay on Wren's website. Every Wren uses it (the address can't be
/// changed in the app); each proves its own room with its own key.
pub const DEFAULT_RELAY: &str = "https://remote.wren.leangvakhim.com";

/// The relay this Wren uses. Debug builds can point at a test relay with
/// WREN_RELAY_URL (e.g. http://localhost:8787).
pub fn relay_url() -> String {
    #[cfg(debug_assertions)]
    if let Some(u) = std::env::var("WREN_RELAY_URL").ok().and_then(|u| check_relay(&u).ok()) {
        return u;
    }
    DEFAULT_RELAY.into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Saved {
    pub enabled: bool,
    /// Always `relay_url()` (set on load; kept in the file for reference).
    pub relay: String,
    /// Wren's private key for proving its room to the relay (base64url, 32 bytes).
    #[serde(default)]
    pub relay_key: String,
    /// Wren's room on the relay = `crypto::room_for(relay public key)`.
    pub room: String,
    /// Wren's private key for the link (base64url, 32 bytes).
    pub host_key: String,
    /// Wren's private key for Web Push (VAPID).
    pub vapid_key: String,
    pub keep_awake: bool,
    pub devices: Vec<Device>,
    /// Authenticator code (optional): asked when a new phone is paired.
    #[serde(default)]
    pub totp: Option<Totp>,
    /// Face ID / fingerprint on the phones (optional).
    #[serde(default)]
    pub passkey_lock: bool,
    /// Phones paired before rooms came from Wren's key had to be removed; say so once.
    #[serde(default)]
    pub repair_note: bool,
    /// Wren's readable name on the relay (e.g. amber-falcon-42), so a phone that
    /// forgot Wren can find it again. Generated once; the person can rename it.
    #[serde(default)]
    pub name: String,
    /// Still the generated name: if another Wren has it, Wren picks another by itself.
    #[serde(default = "yes")]
    pub name_auto: bool,
    /// A phone that forgot Wren may come back with the Wren id + the code / Face ID.
    /// Turns off by itself after too many wrong codes.
    #[serde(default = "yes")]
    pub reconnect: bool,
    /// When reconnecting was turned off by itself (ms; shown in the Phone window).
    #[serde(default)]
    pub reconnect_off_at: Option<u64>,
}

fn yes() -> bool {
    true
}

const ADJECTIVES: &[&str] = &[
    "amber", "brave", "bright", "calm", "clever", "cosy", "crisp", "dusky", "eager", "early", "fair", "fleet", "gentle", "glad", "golden", "green", "happy", "hazel", "honey", "jolly",
    "keen", "kind", "lively", "lucky", "mellow", "merry", "misty", "nimble", "noble", "plucky", "proud", "quick", "quiet", "rosy", "rusty", "sandy", "silver", "sleek", "snowy", "sunny",
    "swift", "tidy", "warm", "wild", "witty", "zesty",
];
const BIRDS: &[&str] = &[
    "finch", "robin", "sparrow", "swallow", "lark", "thrush", "falcon", "heron", "kestrel", "owl", "plover", "puffin", "raven", "starling", "swift", "tern", "warbler", "wagtail", "magpie",
    "kingfisher", "nuthatch", "bunting", "linnet", "pipit", "oriole", "tanager", "petrel", "osprey", "egret", "dove", "jay", "crane", "ibis", "kite", "merlin", "siskin", "sandpiper", "curlew",
];

/// A new readable name like "amber-falcon-42".
pub fn new_name() -> String {
    loop {
        let r = super::crypto::random::<4>();
        let a = ADJECTIVES[usize::from(r[0]) % ADJECTIVES.len()];
        let b = BIRDS[usize::from(r[1]) % BIRDS.len()];
        let name = format!("{a}-{b}-{}", 10 + u16::from_be_bytes([r[2], r[3]]) % 90);
        // (A few combinations are 16 letters long and would read as a Wren id code.)
        if check_name(&name).is_ok() {
            return name;
        }
    }
}

/// The rules the relay uses (relay/src/core.ts `nameOk`), so Wren can say what's wrong at once.
pub fn check_name(raw: &str) -> Result<String, String> {
    let name = raw.trim().to_lowercase();
    let len = name.chars().count();
    if !(3..=32).contains(&len) {
        return Err("Use 3 to 32 characters.".into());
    }
    if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("Use only letters a-z, numbers and \"-\".".into());
    }
    if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return Err("A \"-\" can't be first, last or doubled.".into());
    }
    let compact: String = name.chars().filter(|c| *c != '-').collect();
    let code_like = compact.len() == 16 || (compact.len() == 20 && compact.starts_with("wren"));
    if code_like && compact.chars().all(|c| c.is_ascii_alphanumeric() && c != 'u') {
        return Err("That looks like a Wren id code. Choose a name with words.".into());
    }
    Ok(name)
}

impl Saved {
    fn fresh() -> Self {
        let relay_key = new_secret();
        Self {
            enabled: false,
            relay: relay_url(),
            room: room_of(&relay_key),
            relay_key: b64(&relay_key),
            host_key: b64(&new_secret()),
            vapid_key: b64(&new_secret()),
            keep_awake: true,
            devices: vec![],
            totp: None,
            passkey_lock: false,
            repair_note: false,
            name: new_name(),
            name_auto: true,
            reconnect: true,
            reconnect_off_at: None,
        }
    }
}

fn room_of(relay_key: &[u8]) -> String {
    secret_key(relay_key).map(|k| room_for(&public_raw(&k))).unwrap_or_default()
}

pub fn path(app_data: &Path) -> PathBuf {
    app_data.join("remote.json")
}

pub fn load(app_data: &Path) -> Saved {
    match fs::read_to_string(path(app_data)).ok().and_then(|s| serde_json::from_str::<Saved>(&s).ok()) {
        Some(mut s) if !s.host_key.is_empty() && !s.vapid_key.is_empty() => {
            s.relay = relay_url();
            // Wren 0.2.x had a random room and an access key: make the room Wren's own.
            // Phones paired with the old room can't find this one, so they pair again.
            let key = unb64(&s.relay_key).ok().filter(|k| secret_key(k).is_ok());
            let key = key.unwrap_or_else(|| {
                let k = new_secret().to_vec();
                s.relay_key = b64(&k);
                k
            });
            if s.name.is_empty() {
                s.name = new_name();
                s.name_auto = true;
            }
            let room = room_of(&key);
            if s.room != room {
                if !s.devices.is_empty() {
                    s.repair_note = true;
                }
                s.devices.clear();
                s.room = room;
            }
            s
        }
        _ => Saved::fresh(),
    }
}

/// Atomic write, private to this user.
pub fn save(app_data: &Path, s: &Saved) -> Result<(), String> {
    fs::create_dir_all(app_data).map_err(|e| e.to_string())?;
    let tmp = app_data.join("remote.json.tmp");
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    {
        use std::io::Write;
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().ok();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).ok();
    }
    fs::rename(&tmp, path(app_data)).map_err(|e| e.to_string())
}

/// Accepts "https://relay.example.com" (and http:// only for this computer).
/// Returns the base URL without a trailing slash.
pub fn check_relay(url: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    let (scheme, rest) = url.split_once("://").ok_or("The relay address must start with https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = host.rsplit_once(':').map(|(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host }).unwrap_or(host);
    if host.is_empty() || host.contains('@') || rest.contains(['?', '#']) {
        return Err("That isn't a relay address (example: https://remote.example.com).".into());
    }
    let local = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    match scheme {
        "https" => Ok(url.to_string()),
        "http" if local => Ok(url.to_string()),
        "http" => Err("The relay address must use https:// (plain http is only allowed for this computer).".into()),
        _ => Err("The relay address must start with https://".into()),
    }
}

/// wss://host/path/host for a relay base URL.
pub fn host_socket_url(relay: &str) -> String {
    if let Some(rest) = relay.strip_prefix("https://") {
        format!("wss://{rest}/host")
    } else {
        format!("ws://{}/host", relay.trim_start_matches("http://"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::crypto::random;

    #[test]
    fn relay_addresses() {
        assert_eq!(check_relay(" https://remote.example.com/ ").unwrap(), "https://remote.example.com");
        assert_eq!(check_relay("https://example.com/wren").unwrap(), "https://example.com/wren");
        assert_eq!(check_relay("http://localhost:8787").unwrap(), "http://localhost:8787");
        assert_eq!(check_relay("http://127.0.0.1:8787").unwrap(), "http://127.0.0.1:8787");
        assert!(check_relay("http://remote.example.com").is_err());
        assert!(check_relay("http://localhost.evil.com").is_err());
        assert!(check_relay("ftp://x").is_err());
        assert!(check_relay("https://user@x.com").is_err());
        assert!(check_relay("remote.example.com").is_err());
        assert_eq!(host_socket_url("https://example.com/wren"), "wss://example.com/wren/host");
        assert_eq!(host_socket_url("http://localhost:8787"), "ws://localhost:8787/host");
    }

    #[test]
    fn names_follow_the_relays_rules() {
        for _ in 0..2000 {
            let n = new_name();
            assert_eq!(check_name(&n).unwrap(), n);
        }
        assert_eq!(check_name("  Vakhim-Mac ").unwrap(), "vakhim-mac");
        for bad in ["ab", "-ab", "ab-", "a--b", "a b", "café", &"x".repeat(33), "WREN-008J-4CT4-ANK7-F24S", "008j4ct4ank7f24s"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn saved_file_is_private_and_reloads() {
        let dir = std::env::temp_dir().join(format!("wren-remote-{}", b64(&random::<6>())));
        let mut s = load(&dir);
        assert!(!s.enabled);
        assert!(s.name_auto && s.reconnect && check_name(&s.name).is_ok());
        assert_eq!(s.room.len(), 22);
        assert_eq!(s.relay, relay_url());
        s.relay = "https://r.example".into();
        save(&dir, &s).unwrap();
        let again = load(&dir);
        assert_eq!(again.room, s.room);
        assert_eq!(again.host_key, s.host_key);
        // The address can't be changed (an edited file is put back).
        assert_eq!(again.relay, relay_url());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(path(&dir)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_old_random_room_becomes_wrens_own() {
        let dir = std::env::temp_dir().join(format!("wren-remote-{}", b64(&random::<6>())));
        fs::create_dir_all(&dir).unwrap();
        // As Wren 0.2.x saved it: access key, random room, one paired phone.
        let old = serde_json::json!({
            "enabled": true, "relay": "https://my.relay", "access_key": "wren_x", "room": "AAAAAAAAAAAAAAAAAAAAAA",
            "host_key": b64(&new_secret()), "vapid_key": b64(&new_secret()), "keep_awake": true,
            "devices": [{ "id": "ph-1", "name": "Phone", "key": "k", "added_at": 1, "last_seen": 1 }]
        });
        fs::write(path(&dir), old.to_string()).unwrap();
        let s = load(&dir);
        assert!(s.enabled);
        assert_eq!(s.relay, relay_url());
        assert_ne!(s.room, "AAAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(s.room, room_of(&unb64(&s.relay_key).unwrap()));
        assert!(s.devices.is_empty() && s.repair_note);
        save(&dir, &s).unwrap();
        let again = load(&dir);
        assert_eq!(again.room, s.room);
        assert!(!serde_json::to_string(&again).unwrap().contains("access_key"));
        fs::remove_dir_all(dir).ok();
    }
}
