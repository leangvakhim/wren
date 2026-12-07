//! Phone link: paired phones control Wren through a relay (relay/src/core.ts).
//!
//! This side keeps one WebSocket to the relay (proving its room with its own
//! key, so no shared access key), does the end-to-end handshake with each
//! phone (crypto.rs), asks the person on this computer before a new phone is
//! paired, checks the authenticator code (needed for every phone; the first
//! phone sets it up) and the optional Face ID lock (twofa.rs), lets a phone
//! that forgot Wren come back with the Wren id + code / Face ID, claims Wren's
//! readable name on the relay,
//! stores phone uploads as attachments, sends Web Push (push.rs), and hands
//! every other phone request to the UI, which runs it through the same pane
//! code as typing on this computer and answers with `send`. A locked phone
//! gets nothing but its lock screen. The relay sees only public keys, random
//! nonces and sealed boxes.

pub mod awake;
pub mod crypto;
pub mod push;
pub mod store;
pub mod twofa;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::attachments;
use crypto::{b64, random, unb64};
use store::{Device, Saved};

/// How long a QR code can be used.
const PAIR_MS: u64 = 10 * 60 * 1000;
/// A phone upload (sent in chunks) can't be bigger than this.
const MAX_UPLOAD: usize = 25 * 1024 * 1024;
/// Largest message to a phone (the relay allows 1 MiB per frame after sealing).
const MAX_SEND: usize = 700 * 1024;
/// One push per phone + pane + kind in this time.
const PUSH_QUIET_MS: u64 = 15_000;
/// Face ID lock: a phone away (page hidden or closed) this long unlocks again.
const AWAY_MS: u64 = 5 * 60 * 1000;

fn away_ms() -> u64 {
    #[cfg(test)]
    if let Some(ms) = std::env::var("WREN_TEST_AWAY_MS").ok().and_then(|v| v.parse().ok()) {
        return ms;
    }
    AWAY_MS
}
/// Wrong authenticator codes before a phone has to wait.
const CODE_TRIES: u32 = 5;
const CODE_WAIT_MS: u64 = 15 * 60 * 1000;
/// Wrong codes from phones coming back with the Wren id, within a day, before
/// reconnecting turns off by itself.
const RECONNECT_TRIES_PER_DAY: usize = 10;
/// Phones coming back with the Wren id at the same time.
const MAX_RECONNECTING: usize = 4;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// What the UI hears about the phone link.
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteEvent {
    Status { view: RemoteView },
    /// A paired phone finished the handshake.
    Connected { conn: u64, device: String, name: String },
    Disconnected { conn: u64 },
    /// Something a phone asks Wren to do (answer with `send(conn, {t:"res", id, ...})`).
    Request { conn: u64, device: String, msg: Value },
    /// A phone used the QR code (or, `unlock`, wants in without Face ID / code):
    /// ask the person on this computer.
    PairRequest { conn: u64, name: String, unlock: bool },
    /// A phone that forgot Wren came back with the Wren id (`replaced`: it took
    /// the place of a paired phone).
    Reconnected { name: String, replaced: bool },
    /// Too many wrong codes: reconnecting with the Wren id turned off by itself.
    ReconnectOff,
}

#[derive(Serialize, Clone, Debug)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub added_at: u64,
    pub last_seen: u64,
    pub connected: bool,
    /// Connected but not unlocked yet (Face ID / code / waiting for this computer).
    pub locked: bool,
    pub push: bool,
    pub passkey: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct RemoteView {
    pub enabled: bool,
    pub relay: String,
    /// This Wren's room on the relay (what the relay's owner would block).
    pub room: String,
    pub keep_awake: bool,
    pub totp: bool,
    pub passkey_lock: bool,
    /// Phones paired with an older Wren must be paired again.
    pub repair_note: bool,
    /// Readable name on the relay (e.g. amber-falcon-42).
    pub wren_name: String,
    /// pending | ok | taken | invalid (the relay's answer to the name).
    pub name_state: String,
    /// The fixed code: WREN-XXXX-XXXX-XXXX-XXXX.
    pub wren_code: String,
    /// Phones that forgot Wren may come back with the Wren id.
    pub reconnect: bool,
    /// When reconnecting turned off by itself (too many wrong codes).
    pub reconnect_off_at: Option<u64>,
    /// off | connecting | online | offline | error
    pub status: String,
    pub error: Option<String>,
    pub host_name: String,
    pub devices: Vec<DeviceView>,
    /// ms; a QR code is shown until then.
    pub pairing_until: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct TotpSetup {
    /// For typing into the app: base32 in groups of 4.
    pub secret: String,
    pub uri: String,
    pub svg: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct PairCode {
    pub url: String,
    pub svg: String,
    pub expires_at: u64,
}

enum Stage {
    /// Waiting for the phone's hello.
    Hello,
    /// A new phone; the person on this computer hasn't answered yet.
    Waiting { device: Device, nonce: Vec<u8> },
    Ready {
        device: String,
        ch: Box<crypto::Channel>,
        /// What the phone must do before it gets anything else.
        lock: Option<Lock>,
        /// Shown to the person (Face ID, code, just paired, allowed on this computer, or recently active).
        trusted: bool,
        /// The UI was told (Connected) and sends this phone its updates.
        announced: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Lock {
    /// Type the authenticator code.
    Code,
    /// No authenticator code on this computer yet: the phone sets it up with this secret.
    Setup(Vec<u8>),
    /// Make a passkey (Face ID / fingerprint) with this challenge.
    Register(Vec<u8>),
    /// Face ID offered once (the phone may say "Not now"), with this challenge.
    Offer(Vec<u8>),
    /// Use the passkey with this challenge.
    Unlock(Vec<u8>),
    /// Needs the person on this computer (no code set up); the phone may ask.
    Ask,
    /// The person on this computer was asked.
    Asking,
    /// A phone that forgot Wren came back with the Wren id: the code, or Face ID
    /// with this challenge, first.
    Reconnect(Vec<u8>),
    /// Checked: which paired phone it is (Some = the one whose Face ID was used).
    Which(Option<String>),
}

impl Lock {
    fn need(&self) -> &'static str {
        match self {
            Lock::Code => "code",
            Lock::Setup(_) => "setup",
            Lock::Register(_) => "register",
            Lock::Offer(_) => "offer",
            Lock::Unlock(_) => "unlock",
            Lock::Ask => "ask",
            Lock::Asking => "asking",
            Lock::Reconnect(_) => "reconnect",
            Lock::Which(_) => "which",
        }
    }
}

struct Conn {
    stage: Stage,
    /// The phone's page is on screen (no push needed for it).
    visible: bool,
}

struct Upload {
    conn: u64,
    name: String,
    size: usize,
    buf: Vec<u8>,
}

struct Inner {
    app_data: PathBuf,
    saved: Saved,
    status: &'static str,
    error: Option<String>,
    conns: HashMap<u64, Conn>,
    ui: Option<Channel<RemoteEvent>>,
    pairing: Option<(Vec<u8>, u64)>,
    out: Option<mpsc::UnboundedSender<String>>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    uploads: HashMap<String, Upload>,
    push_quiet: HashMap<String, u64>,
    awake: Option<awake::Guard>,
    host_name: String,
    attachments: Option<Arc<attachments::Store>>,
    /// An authenticator secret being set up (not saved until a code checks out).
    totp_pending: Option<Vec<u8>>,
    /// When each phone was last in use (ms; memory only).
    active: HashMap<String, u64>,
    /// Wrong codes per phone: (count, wait until ms).
    code_fails: HashMap<String, (u32, u64)>,
    /// Phones coming back with the Wren id, by connection (not saved until
    /// they pass the code / Face ID and say which phone they are).
    provisional: HashMap<u64, Device>,
    /// Wrong codes from those phones: times (last day), wrong in a row, wait until.
    re_fails: Vec<u64>,
    re_streak: u32,
    re_wait: u64,
    /// pending | ok | taken | invalid
    name_state: &'static str,
    /// Generated names tried on this connection (another Wren had them).
    name_tries: u32,
    /// A rename waiting for the relay's answer: (name, answer).
    name_wait: Option<(String, tokio::sync::oneshot::Sender<Result<String, String>>)>,
    /// Push alerts to send (title, body, phone to leave out); sent by `Remote` after each frame.
    alerts: Vec<(String, String, String)>,
}

impl Inner {
    fn view(&self) -> RemoteView {
        let connected: Vec<(&str, bool)> = self
            .conns
            .values()
            .filter_map(|c| match &c.stage {
                Stage::Ready { device, lock, .. } => Some((device.as_str(), lock.is_some())),
                _ => None,
            })
            .collect();
        RemoteView {
            enabled: self.saved.enabled,
            relay: self.saved.relay.clone(),
            room: self.saved.room.clone(),
            keep_awake: self.saved.keep_awake,
            totp: self.saved.totp.is_some(),
            passkey_lock: self.saved.passkey_lock,
            repair_note: self.saved.repair_note,
            wren_name: self.saved.name.clone(),
            name_state: self.name_state.to_string(),
            wren_code: crypto::wren_code(&self.saved.room),
            reconnect: self.saved.reconnect,
            reconnect_off_at: self.saved.reconnect_off_at,
            status: self.status.to_string(),
            error: self.error.clone(),
            host_name: self.host_name.clone(),
            devices: self
                .saved
                .devices
                .iter()
                .map(|d| DeviceView {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    added_at: d.added_at,
                    last_seen: d.last_seen,
                    connected: connected.iter().any(|(id, _)| *id == d.id),
                    locked: connected.iter().any(|(id, locked)| *id == d.id && *locked) && !connected.iter().any(|(id, locked)| *id == d.id && !*locked),
                    push: d.push.is_some(),
                    passkey: d.passkey.is_some(),
                })
                .collect(),
            pairing_until: self.pairing.as_ref().map(|(_, t)| *t).filter(|t| *t > now_ms()),
        }
    }

    fn emit(&self, ev: RemoteEvent) {
        if let Some(ui) = &self.ui {
            let _ = ui.send(ev);
        }
    }

    fn emit_status(&self) {
        self.emit(RemoteEvent::Status { view: self.view() });
    }

    fn save(&self) {
        if let Err(e) = store::save(&self.app_data, &self.saved) {
            eprintln!("wren: couldn't save the phone link settings: {e}");
        }
    }

    fn relay_send(&self, frame: Value) {
        if let Some(out) = &self.out {
            let _ = out.send(frame.to_string());
        }
    }

    /// A plain (not encrypted) handshake message to a phone.
    fn plain(&self, conn: u64, msg: Value) {
        self.relay_send(json!({ "t": "msg", "c": conn, "d": msg.to_string() }));
    }

    fn kick(&mut self, conn: u64) {
        self.relay_send(json!({ "t": "kick", "c": conn }));
        self.uploads.retain(|_, u| u.conn != conn);
        self.provisional.remove(&conn);
        if let Some(c) = self.conns.remove(&conn)
            && !matches!(c.stage, Stage::Hello)
        {
            self.emit(RemoteEvent::Disconnected { conn });
        }
    }

    fn deny(&mut self, conn: u64, why: &str) {
        self.plain(conn, json!({ "t": "deny", "why": why }));
        self.kick(conn);
    }

    /// Seal and send an app message to one ready, unlocked phone.
    fn seal(&mut self, conn: u64, msg: &Value) -> Result<(), String> {
        if let Some(Conn { stage: Stage::Ready { lock: Some(_), .. }, .. }) = self.conns.get(&conn) {
            return Err("that phone is locked".into());
        }
        self.seal_raw(conn, msg)
    }

    /// Seal and send to a ready phone, locked or not (its lock screen, answers to its own requests).
    fn seal_raw(&mut self, conn: u64, msg: &Value) -> Result<(), String> {
        let text = msg.to_string();
        if text.len() > MAX_SEND {
            return Err("message too big for the phone link".into());
        }
        let Some(Conn { stage: Stage::Ready { ch, .. }, .. }) = self.conns.get_mut(&conn) else {
            return Err("that phone isn't connected".into());
        };
        let d = json!({ "t": "e", "d": ch.send.seal(text.as_bytes()) }).to_string();
        self.relay_send(json!({ "t": "msg", "c": conn, "d": d }));
        Ok(())
    }

    fn reply(&mut self, conn: u64, id: &Value, result: Result<Value, String>) {
        let msg = match result {
            Ok(data) => json!({ "t": "res", "id": id, "ok": true, "data": data }),
            Err(e) => json!({ "t": "res", "id": id, "ok": false, "error": e }),
        };
        let _ = self.seal_raw(conn, &msg);
    }

    fn host_secret(&self) -> Result<p256::SecretKey, String> {
        crypto::secret_key(&unb64(&self.saved.host_key)?)
    }

    fn relay_secret(&self) -> Result<p256::SecretKey, String> {
        crypto::secret_key(&unb64(&self.saved.relay_key)?)
    }

    /// A paired phone, or one coming back with the Wren id on `conn`.
    fn device(&self, conn: u64, id: &str) -> Option<Device> {
        self.saved.devices.iter().find(|d| d.id == id).cloned().or_else(|| self.provisional.get(&conn).filter(|d| d.id == id).cloned())
    }

    /// Phones may come back with the Wren id (and there's something to check them with).
    fn reconnect_allowed(&self) -> bool {
        self.saved.reconnect && (self.saved.totp.is_some() || self.saved.devices.iter().any(|d| d.passkey.is_some()))
    }

    /// A phone that only knows the room (it typed the Wren id) asks who's there:
    /// Wren's link key, signed with the key its room comes from.
    fn who(&mut self, conn: u64) {
        let (Ok(rk), Ok(hk)) = (self.relay_secret(), self.host_secret()) else { return self.deny(conn, "error") };
        let host = b64(&crypto::public_raw(&hk));
        let msg = json!({ "t": "id", "v": 1, "relay": b64(&crypto::public_raw(&rk)), "host": host, "sig": crypto::host_id_sig(&rk, &host), "name": self.saved.name });
        self.plain(conn, msg);
    }

    fn vapid_public(&self) -> String {
        unb64(&self.saved.vapid_key)
            .ok()
            .and_then(|k| crypto::secret_key(&k).ok())
            .map(|k| b64(&crypto::public_raw(&k)))
            .unwrap_or_default()
    }

    /// The phone is allowed in: finish the handshake.
    fn accept(&mut self, conn: u64, device: &Device, phone_nonce: &[u8], fresh: bool) {
        let (Ok(host), Ok(key)) = (self.host_secret(), unb64(&device.key).and_then(|k| crypto::public_key(&k))) else {
            return self.deny(conn, "error");
        };
        let host_nonce = random::<16>();
        let ch = crypto::Channel::host(&host, &key, phone_nonce, &host_nonce);
        self.plain(conn, json!({ "t": "welcome", "n": b64(&host_nonce) }));
        // In use a moment ago (e.g. the connection dropped and came back): no Face ID again.
        let recent = self.active.get(&device.id).is_some_and(|t| now_ms().saturating_sub(*t) < away_ms());
        let trusted = fresh || recent;
        let Some(c) = self.conns.get_mut(&conn) else { return };
        c.stage = Stage::Ready { device: device.id.clone(), ch: Box::new(ch), lock: None, trusted, announced: false };
        if let Some(d) = self.saved.devices.iter_mut().find(|d| d.id == device.id) {
            d.last_seen = now_ms();
        }
        self.save();
        let ready = json!({
            "t": "ready",
            "host": self.host_name,
            "version": env!("CARGO_PKG_VERSION"),
            "vapid": self.vapid_public(),
            "device": { "id": device.id, "name": device.name },
            "push_kinds": self.saved.devices.iter().find(|d| d.id == device.id).map(|d| d.push_kinds.clone()).unwrap_or_default(),
            "passkey": device.passkey.is_some(),
            "wren": { "name": self.saved.name, "code": crypto::wren_code(&self.saved.room) },
        });
        let _ = self.seal_raw(conn, &ready);
        self.relock(conn);
        self.emit_status();
    }

    /// What a phone must do before it gets in (None = nothing).
    fn needed_lock(&self, device: &Device, trusted: bool) -> Option<Lock> {
        let totp = self.saved.totp.is_some();
        if totp && device.needs_code {
            return Some(Lock::Code);
        }
        // Face ID lock first: a phone that isn't unlocked can't set anything up.
        if self.saved.passkey_lock && !trusted {
            return Some(match (&device.passkey, totp) {
                (Some(_), _) => Lock::Unlock(random::<32>().to_vec()),
                (None, true) => Lock::Code,
                (None, false) => Lock::Ask,
            });
        }
        // Every phone needs the authenticator code; the first one sets it up.
        if !totp {
            return Some(Lock::Setup(twofa::new_totp_secret()));
        }
        if device.passkey.is_none() {
            if self.saved.passkey_lock {
                return Some(Lock::Register(random::<32>().to_vec()));
            }
            if !device.face_offered {
                return Some(Lock::Offer(random::<32>().to_vec()));
            }
        }
        None
    }

    /// Works out the phone's lock again and tells the phone (and the UI) what changed.
    fn relock(&mut self, conn: u64) {
        let Some(Conn { stage: Stage::Ready { device, lock, trusted, .. }, .. }) = self.conns.get(&conn) else { return };
        let (device, old, trusted) = (device.clone(), lock.clone(), *trusted);
        // Coming back with the Wren id: stays at its step until it's done.
        if let Some(d) = self.provisional.get(&conn).filter(|d| d.id == device).cloned() {
            let next = match old {
                Some(l @ (Lock::Reconnect(_) | Lock::Which(_))) => l,
                _ => Lock::Reconnect(random::<32>().to_vec()),
            };
            return self.set_lock(conn, &d, Some(next), None);
        }
        let Some(d) = self.saved.devices.iter().find(|d| d.id == device).cloned() else { return };
        let mut next = self.needed_lock(&d, trusted);
        // A question already on this computer's screen stays there.
        if old == Some(Lock::Asking) && next == Some(Lock::Ask) {
            next = Some(Lock::Asking);
        }
        // The same step keeps its secret / challenge (the phone may be showing it).
        if let (Some(o), Some(n)) = (&old, &next)
            && std::mem::discriminant(o) == std::mem::discriminant(n)
        {
            next = old.clone();
        }
        // Nothing changed: the phone is already showing this step.
        if next.is_some() && next == old {
            return;
        }
        self.set_lock(conn, &d, next, None);
    }

    fn set_lock(&mut self, conn: u64, d: &Device, next: Option<Lock>, error: Option<&str>) {
        let Some(Conn { stage: Stage::Ready { lock, announced, .. }, .. }) = self.conns.get_mut(&conn) else { return };
        let was_locked = lock.is_some();
        *lock = next.clone();
        let was_announced = *announced;
        *announced = next.is_none();
        let (origin, rp) = twofa::origin_and_rp(&self.saved.relay).unwrap_or_default();
        match &next {
            None => {
                if was_locked {
                    let _ = self.seal_raw(conn, &json!({ "t": "unlocked" }));
                }
                self.active.insert(d.id.clone(), now_ms());
                if !was_announced {
                    self.emit(RemoteEvent::Connected { conn, device: d.id.clone(), name: d.name.clone() });
                }
            }
            Some(l) => {
                let challenge = match l {
                    Lock::Register(c) | Lock::Offer(c) | Lock::Unlock(c) | Lock::Reconnect(c) => b64(c),
                    _ => String::new(),
                };
                let mut msg = json!({
                    "t": "lock",
                    "need": l.need(),
                    "code": self.saved.totp.is_some(),
                    "challenge": challenge,
                    "cred": d.passkey.as_ref().map(|p| p.id.clone()),
                    "rp": rp,
                    "origin": origin,
                    "user": b64(d.id.as_bytes()),
                    "name": d.name,
                    "host": self.host_name,
                    "wren": self.saved.name,
                    "error": error,
                });
                match l {
                    Lock::Setup(secret) => {
                        msg["totp"] = json!({ "secret": twofa::totp_secret_text(secret), "uri": twofa::totp_uri(secret, &self.host_name) });
                    }
                    Lock::Reconnect(_) => {
                        msg["creds"] = json!(self.saved.devices.iter().filter_map(|d| d.passkey.as_ref().map(|p| p.id.clone())).collect::<Vec<_>>());
                    }
                    Lock::Which(via) => {
                        let mut phones: Vec<&Device> = self.saved.devices.iter().collect();
                        phones.sort_by_key(|d| std::cmp::Reverse(d.last_seen));
                        msg["phones"] = json!(phones.iter().map(|d| json!({ "id": d.id, "name": d.name, "last_seen": d.last_seen })).collect::<Vec<_>>());
                        msg["via"] = json!(via);
                    }
                    _ => {}
                }
                let _ = self.seal_raw(conn, &msg);
                if was_announced {
                    self.emit(RemoteEvent::Disconnected { conn });
                }
            }
        }
        self.emit_status();
    }

    /// The phone's lock screen: a code, a passkey, or "ask the computer".
    fn unlock_op(&mut self, conn: u64, device: &str, op: &str, msg: &Value, id: &Value) {
        let Some(Conn { stage: Stage::Ready { lock, .. }, .. }) = self.conns.get(&conn) else { return };
        let Some(lock) = lock.clone() else { return self.reply(conn, id, Err("This phone isn't locked.".into())) };
        let Some(d) = self.device(conn, device) else { return };
        let s = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("");
        let bytes = |k: &str| unb64(s(k)).unwrap_or_default();
        let (origin, rp) = twofa::origin_and_rp(&self.saved.relay).unwrap_or_default();
        /// What happens after a check passed.
        enum Then {
            /// Work out the lock again (trusted now).
            Relock,
            /// Go to this step.
            Step(Lock),
            /// Already handled.
            Done,
        }
        let result: Result<Then, String> = match (op, &lock) {
            ("unlock_code", Lock::Reconnect(_)) => match self.check_reconnect_code(s("code")) {
                Err(e) if !self.saved.reconnect => {
                    self.reply(conn, id, Err(e));
                    return self.deny(conn, "noreconnect");
                }
                r => r.map(|_| Then::Step(Lock::Which(None))),
            },
            ("unlock_code", _) => self.check_code(&d.id, s("code")).map(|_| {
                if let Some(x) = self.saved.devices.iter_mut().find(|x| x.id == d.id) {
                    x.needs_code = false;
                }
                self.save();
                Then::Relock
            }),
            ("totp_setup", Lock::Setup(secret)) => match twofa::totp_check(secret, s("code"), now_ms(), 0) {
                Some(step) => {
                    self.saved.totp = Some(store::Totp { secret: b64(secret), used: step });
                    self.code_fails.clear();
                    if let Some(x) = self.saved.devices.iter_mut().find(|x| x.id == d.id) {
                        x.needs_code = false;
                    }
                    self.save();
                    Ok(Then::Relock)
                }
                None => Err("That code isn't right. Check that the phone's clock is set automatically, and type the newest code.".into()),
            },
            ("passkey_register", Lock::Register(ch) | Lock::Offer(ch)) => twofa::check_registration(ch, &origin, &rp, &bytes("client"), &bytes("auth"), &bytes("pub")).map(|_| {
                if let Some(x) = self.saved.devices.iter_mut().find(|x| x.id == d.id) {
                    x.passkey = Some(store::Passkey { id: s("cred").chars().take(1400).collect(), key: b64(&bytes("pub")) });
                    x.face_offered = true;
                }
                self.save();
                Then::Relock
            }),
            ("passkey_skip", Lock::Offer(_)) => {
                if let Some(x) = self.saved.devices.iter_mut().find(|x| x.id == d.id) {
                    x.face_offered = true;
                }
                self.save();
                Ok(Then::Relock)
            }
            ("passkey_unlock", Lock::Unlock(ch)) => match &d.passkey {
                Some(pk) if pk.id == s("cred") => twofa::check_assertion(ch, &origin, &rp, &unb64(&pk.key).unwrap_or_default(), &bytes("client"), &bytes("auth"), &bytes("sig")).map(|_| Then::Relock),
                _ => Err("That passkey isn't the one this phone set up. Use the code or ask on the computer.".into()),
            },
            ("passkey_unlock", Lock::Reconnect(ch)) => match self.saved.devices.iter().find(|x| x.passkey.as_ref().is_some_and(|p| p.id == s("cred"))) {
                Some(owner) => {
                    let key = unb64(&owner.passkey.as_ref().map(|p| p.key.clone()).unwrap_or_default()).unwrap_or_default();
                    let owner = owner.id.clone();
                    twofa::check_assertion(ch, &origin, &rp, &key, &bytes("client"), &bytes("auth"), &bytes("sig")).map(|_| Then::Step(Lock::Which(Some(owner))))
                }
                None => Err("That passkey isn't one of this computer's phones. Type the code from your authenticator app.".into()),
            },
            ("reconnect_pick", Lock::Which(_)) => {
                let pick = msg.get("device").and_then(Value::as_str).map(String::from);
                self.reply(conn, id, Ok(Value::Null));
                if let Err(e) = self.finish_reconnect(conn, pick.as_deref()) {
                    self.set_lock(conn, &d, Some(Lock::Which(None)), Some(&e));
                }
                Ok(Then::Done)
            }
            ("unlock_ask", Lock::Reconnect(_) | Lock::Which(_) | Lock::Setup(_)) => Err("Type the code from your authenticator app.".into()),
            ("unlock_ask", _) => {
                if matches!(lock, Lock::Code) && self.saved.totp.is_some() && d.needs_code {
                    Err("Type the code from your authenticator app.".into())
                } else {
                    self.reply(conn, id, Ok(Value::Null));
                    self.set_lock(conn, &d, Some(Lock::Asking), None);
                    self.emit(RemoteEvent::PairRequest { conn, name: d.name.clone(), unlock: true });
                    return;
                }
            }
            ("passkey_register" | "passkey_skip", _) => Err("Face ID isn't being set up right now.".into()),
            ("passkey_unlock", _) => Err("This phone doesn't need Face ID right now.".into()),
            ("totp_setup", _) => Err("The authenticator code is already set up. Type its code.".into()),
            ("reconnect_pick", _) => Err("Check the code first.".into()),
            _ => Err("unknown".into()),
        };
        match result {
            Ok(Then::Done) => {}
            Ok(then) => {
                if let Some(Conn { stage: Stage::Ready { trusted, .. }, .. }) = self.conns.get_mut(&conn) {
                    *trusted = true;
                }
                self.reply(conn, id, Ok(Value::Null));
                match then {
                    Then::Step(l) => self.set_lock(conn, &d, Some(l), None),
                    _ => {
                        self.relock(conn);
                        // The code was just set up: other phones waiting at the same step move on.
                        if op == "totp_setup" {
                            self.relock_all(true);
                        }
                    }
                }
            }
            Err(e) => {
                self.reply(conn, id, Err(e.clone()));
                // Challenges are used once: a failed try gets a new one.
                let next = match &lock {
                    Lock::Register(_) => Some(Lock::Register(random::<32>().to_vec())),
                    Lock::Offer(_) => Some(Lock::Offer(random::<32>().to_vec())),
                    Lock::Reconnect(_) if op == "passkey_unlock" => Some(Lock::Reconnect(random::<32>().to_vec())),
                    Lock::Unlock(_) => self.needed_lock(&d, false),
                    _ => None,
                };
                if next.is_some() {
                    self.set_lock(conn, &d, next, Some(&e));
                }
            }
        }
    }

    /// A phone that came back with the Wren id passed the check and said which phone it is.
    fn finish_reconnect(&mut self, conn: u64, pick: Option<&str>) -> Result<(), String> {
        let mut d = self.provisional.get(&conn).cloned().ok_or("Start again.")?;
        let replaced = match pick {
            Some(old_id) => {
                let i = self.saved.devices.iter().position(|x| x.id == old_id).ok_or("That phone isn't paired any more. Choose another, or \"This is a new phone\".")?;
                let old = self.saved.devices.remove(i);
                d.name = old.name;
                d.added_at = old.added_at;
                d.push_kinds = old.push_kinds;
                d.passkey = old.passkey;
                d.face_offered = old.face_offered;
                // The old page (if it's still open somewhere) can't get in any more.
                let conns: Vec<u64> = self.conns.iter().filter(|(_, c)| matches!(&c.stage, Stage::Ready { device, .. } if *device == old.id)).map(|(k, _)| *k).collect();
                for c in conns {
                    self.deny(c, "removed");
                }
                self.active.remove(&old.id);
                self.code_fails.remove(&old.id);
                true
            }
            None => false,
        };
        self.provisional.remove(&conn);
        d.needs_code = false;
        d.last_seen = now_ms();
        self.saved.devices.push(d.clone());
        self.save();
        if let Some(Conn { stage: Stage::Ready { trusted, .. }, .. }) = self.conns.get_mut(&conn) {
            *trusted = true;
        }
        let paired = json!({ "t": "paired", "device": { "id": d.id, "name": d.name }, "host": self.host_name, "passkey": d.passkey.is_some() });
        let _ = self.seal_raw(conn, &paired);
        self.relock(conn);
        self.emit(RemoteEvent::Reconnected { name: d.name.clone(), replaced });
        self.alerts.push(("A phone reconnected with your Wren id".into(), format!("“{}” is using Wren on {} again. Not you? Remove it in Wren → Phone.", d.name, self.host_name), d.id.clone()));
        Ok(())
    }

    /// A code from a phone coming back with the Wren id. Guessing is slowed
    /// down for all of them together (they're new phones each time).
    fn check_reconnect_code(&mut self, code: &str) -> Result<(), String> {
        let now = now_ms();
        if self.re_wait > now {
            return Err(format!("Too many wrong codes. Try again in {} min.", (self.re_wait - now).div_ceil(60_000)));
        }
        let Some(t) = self.saved.totp.as_mut() else { return Err("That computer has no authenticator code yet. Use Face ID, or scan a new pairing code.".into()) };
        let secret = unb64(&t.secret)?;
        if let Some(step) = twofa::totp_check(&secret, code, now, t.used) {
            t.used = step;
            self.re_streak = 0;
            self.save();
            return Ok(());
        }
        self.re_streak += 1;
        self.re_fails.retain(|t| now.saturating_sub(*t) < 86_400_000);
        self.re_fails.push(now);
        if self.re_fails.len() >= RECONNECT_TRIES_PER_DAY {
            self.saved.reconnect = false;
            self.saved.reconnect_off_at = Some(now);
            self.re_fails.clear();
            self.save();
            self.emit(RemoteEvent::ReconnectOff);
            // Everyone else trying right now is stopped too.
            let others: Vec<u64> = self.provisional.keys().copied().collect();
            for c in others {
                self.deny(c, "noreconnect");
            }
            self.emit_status();
            return Err("Too many wrong codes: reconnecting with the Wren id is now off. Turn it back on in Wren → Phone on the computer.".into());
        }
        if self.re_streak >= CODE_TRIES {
            self.re_streak = 0;
            self.re_wait = now + CODE_WAIT_MS;
            return Err(format!("That code isn't right. Too many tries: wait {} min.", CODE_WAIT_MS / 60_000));
        }
        Err("That code isn't right (or was already used). Type the newest code from your authenticator app.".into())
    }

    fn check_code(&mut self, device: &str, code: &str) -> Result<(), String> {
        let now = now_ms();
        let (fails, until) = self.code_fails.get(device).copied().unwrap_or((0, 0));
        if until > now {
            return Err(format!("Too many wrong codes. Try again in {} min.", (until - now).div_ceil(60_000)));
        }
        let Some(t) = self.saved.totp.as_mut() else { return Err("The authenticator code isn't set up in Wren.".into()) };
        let secret = unb64(&t.secret)?;
        match twofa::totp_check(&secret, code, now, t.used) {
            Some(step) => {
                t.used = step;
                self.code_fails.remove(device);
                self.save();
                Ok(())
            }
            None => {
                let fails = fails + 1;
                if fails >= CODE_TRIES {
                    self.code_fails.insert(device.to_string(), (0, now + CODE_WAIT_MS));
                    Err(format!("That code isn't right. Too many tries: wait {} min.", CODE_WAIT_MS / 60_000))
                } else {
                    self.code_fails.insert(device.to_string(), (fails, 0));
                    Err("That code isn't right (or was already used). Type the newest code from your authenticator app.".into())
                }
            }
        }
    }

    /// The phone's first message on a connection.
    fn hello(&mut self, conn: u64, m: &Value) {
        let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
        let id = s("dev");
        let (Ok(key), Ok(nonce)) = (unb64(s("pub")), unb64(s("n"))) else { return self.deny(conn, "bad") };
        let id_ok = (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if m.get("t").and_then(Value::as_str) != Some("hello") || m.get("v").and_then(Value::as_u64) != Some(1) || !id_ok || nonce.len() != 16 || crypto::public_key(&key).is_err() {
            return self.deny(conn, "bad");
        }
        let key_b64 = b64(&key);
        if let Some(d) = self.saved.devices.iter().find(|d| d.id == id).cloned() {
            if d.key != key_b64 {
                return self.deny(conn, "unknown");
            }
            return self.accept(conn, &d, &nonce, false);
        }
        let name: String = s("name").chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
        let name = if name.is_empty() { "Phone".to_string() } else { name };
        let Some(mac) = m.get("mac").and_then(Value::as_str).and_then(|x| unb64(x).ok()) else {
            // Typed the Wren id (this phone forgot Wren): the code / Face ID decide.
            if m.get("re").and_then(Value::as_bool) == Some(true) {
                if !self.reconnect_allowed() {
                    return self.deny(conn, "noreconnect");
                }
                if self.provisional.len() >= MAX_RECONNECTING {
                    return self.deny(conn, "busy");
                }
                let device = Device { id: id.to_string(), name, key: key_b64, added_at: now_ms(), last_seen: now_ms(), push: None, push_kinds: vec![], needs_code: false, passkey: None, face_offered: false };
                self.provisional.insert(conn, device.clone());
                return self.accept(conn, &device, &nonce, false);
            }
            return self.deny(conn, "unknown");
        };
        let Some((secret, until)) = self.pairing.clone() else { return self.deny(conn, "expired") };
        if now_ms() > until || !crypto::pair_proof_ok(&secret, &key, &nonce, &mac) {
            return self.deny(conn, "expired");
        }
        // One QR code = one phone.
        self.pairing = None;
        let device = Device {
            id: id.to_string(),
            name: name.clone(),
            key: key_b64,
            added_at: now_ms(),
            last_seen: now_ms(),
            push: None,
            push_kinds: vec![],
            needs_code: self.saved.totp.is_some(),
            passkey: None,
            face_offered: false,
        };
        if let Some(c) = self.conns.get_mut(&conn) {
            c.stage = Stage::Waiting { device, nonce };
        }
        self.plain(conn, json!({ "t": "wait" }));
        self.emit(RemoteEvent::PairRequest { conn, name, unlock: false });
        self.emit_status();
    }

    /// A sealed app message from a ready phone.
    fn app(&mut self, conn: u64, device: String, msg: Value) {
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let locked = matches!(self.conns.get(&conn), Some(Conn { stage: Stage::Ready { lock: Some(_), .. }, .. }));
        let op = msg.get("op").and_then(Value::as_str);
        if !locked && op != Some("visible") {
            self.active.insert(device.clone(), now_ms());
        }
        match op {
            Some("visible") => {
                let on = msg.get("on").and_then(Value::as_bool).unwrap_or(false);
                // Last in use when the page went away; back after a while = Face ID again.
                let away = self.active.get(&device).is_none_or(|t| now_ms().saturating_sub(*t) >= away_ms());
                let mut relock = false;
                if let Some(c) = self.conns.get_mut(&conn) {
                    if let Stage::Ready { trusted, lock: None, .. } = &mut c.stage
                        && on
                        && away
                        && self.saved.passkey_lock
                    {
                        *trusted = false;
                        relock = true;
                    }
                    c.visible = on;
                }
                if relock {
                    self.relock(conn);
                } else if !locked {
                    self.active.insert(device.clone(), now_ms());
                }
            }
            Some(op @ ("unlock_code" | "passkey_register" | "passkey_unlock" | "unlock_ask" | "totp_setup" | "passkey_skip" | "reconnect_pick")) => {
                let op = op.to_string();
                self.unlock_op(conn, &device, &op, &msg, &id);
            }
            _ if locked => self.reply(conn, &id, Err("Unlock Wren on this phone first.".into())),
            // Phone Settings → "Set up Face ID".
            Some("face_setup") => match self.device(conn, &device) {
                Some(d) if d.passkey.is_none() => {
                    self.reply(conn, &id, Ok(Value::Null));
                    self.set_lock(conn, &d, Some(Lock::Offer(random::<32>().to_vec())), None);
                }
                Some(_) => self.reply(conn, &id, Err("Face ID is already set up for this phone.".into())),
                None => {}
            },
            Some("push") => {
                let r = self.set_push(&device, &msg);
                self.reply(conn, &id, r.map(|_| Value::Null));
            }
            Some("upload") => {
                let r = self.upload(conn, &msg);
                self.reply(conn, &id, r);
            }
            _ => self.emit(RemoteEvent::Request { conn, device, msg }),
        }
    }

    fn set_push(&mut self, device: &str, msg: &Value) -> Result<(), String> {
        let sub = msg.get("sub").filter(|v| !v.is_null());
        let sub = match sub {
            Some(s) => {
                let get = |p: &str| s.pointer(p).and_then(Value::as_str).map(String::from).ok_or("bad push subscription");
                let sub = push::Subscription { endpoint: get("/endpoint")?, p256dh: get("/keys/p256dh")?, auth: get("/keys/auth")? };
                if !push::known_service(&sub.endpoint) {
                    return Err("That push service isn't supported.".into());
                }
                Some(sub)
            }
            None => None,
        };
        let kinds: Vec<String> = msg
            .get("kinds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).filter(|k| ["approval", "question", "done", "problems"].contains(k)).map(String::from).collect())
            .unwrap_or_default();
        let d = self.saved.devices.iter_mut().find(|d| d.id == device).ok_or("unknown phone")?;
        d.push = sub;
        d.push_kinds = kinds;
        self.save();
        self.emit_status();
        Ok(())
    }

    /// A file from the phone, in chunks: {u, name, size, last, data(base64)}.
    fn upload(&mut self, conn: u64, msg: &Value) -> Result<Value, String> {
        let s = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("");
        let key = format!("{conn}:{}", s("u"));
        if s("u").is_empty() || s("u").len() > 40 {
            return Err("bad upload".into());
        }
        let chunk = unb64(s("data"))?;
        if !self.uploads.contains_key(&key) {
            let size = msg.get("size").and_then(Value::as_u64).unwrap_or(0) as usize;
            if size == 0 || size > MAX_UPLOAD {
                return Err(format!("Files sent from the phone can be at most {} MB.", MAX_UPLOAD / 1024 / 1024));
            }
            if self.uploads.values().filter(|u| u.conn == conn).count() >= 3 {
                return Err("Too many uploads at once.".into());
            }
            self.uploads.insert(key.clone(), Upload { conn, name: s("name").to_string(), size, buf: Vec::with_capacity(size) });
        }
        let up = self.uploads.get_mut(&key).expect("just inserted");
        if up.buf.len() + chunk.len() > up.size {
            self.uploads.remove(&key);
            return Err("The file was bigger than announced.".into());
        }
        up.buf.extend_from_slice(&chunk);
        if !msg.get("last").and_then(Value::as_bool).unwrap_or(false) {
            return Ok(json!({ "received": up.buf.len() }));
        }
        let up = self.uploads.remove(&key).expect("present");
        if up.buf.len() != up.size {
            return Err("The file didn't arrive completely.".into());
        }
        let store = self.attachments.clone().ok_or("attachments aren't ready")?;
        let mut a = store.save(&up.name, &up.buf)?;
        a.preview = None;
        serde_json::to_value(a).map_err(|e| e.to_string())
    }

    /// Phone frames arriving through the relay.
    fn relay_frame(&mut self, text: &str) {
        let Ok(m) = serde_json::from_str::<Value>(text) else { return };
        let c = m.get("c").and_then(Value::as_u64);
        match (m.get("t").and_then(Value::as_str), c) {
            (Some("open"), Some(c)) => {
                self.conns.insert(c, Conn { stage: Stage::Hello, visible: false });
            }
            (Some("close"), Some(c)) => {
                self.uploads.retain(|_, u| u.conn != c);
                self.provisional.remove(&c);
                if let Some(conn) = self.conns.remove(&c) {
                    if !matches!(conn.stage, Stage::Hello) {
                        self.emit(RemoteEvent::Disconnected { conn: c });
                    }
                    self.emit_status();
                }
            }
            (Some("msg"), Some(c)) => {
                let Some(d) = m.get("d").and_then(Value::as_str) else { return };
                self.phone_frame(c, d);
            }
            (Some("name"), None) => self.name_answer(&m),
            _ => {}
        }
    }

    /// The relay's answer to the name Wren claimed.
    fn name_answer(&mut self, m: &Value) {
        let ok = m.get("ok").and_then(Value::as_bool).unwrap_or(false);
        let name = m.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let why = m.get("why").and_then(Value::as_str).unwrap_or("");
        if let Some((want, tx)) = self.name_wait.take() {
            if want == name {
                let r = if ok {
                    self.saved.name = name.clone();
                    self.saved.name_auto = false;
                    self.name_state = "ok";
                    self.save();
                    Ok(name)
                } else {
                    Err(match why {
                        "taken" => format!("Another Wren already uses “{name}”. Try another name."),
                        "busy" => "Too many name changes today. Try again tomorrow.".into(),
                        _ => "The relay doesn't accept that name. Use 3 to 32 letters a-z, numbers and \"-\".".into(),
                    })
                };
                let _ = tx.send(r);
                return self.emit_status();
            }
            self.name_wait = Some((want, tx));
        }
        if name != self.saved.name {
            return;
        }
        if ok {
            self.name_state = "ok";
        } else if why == "taken" && self.saved.name_auto && self.name_tries < 5 {
            // Another Wren has the generated name: pick another.
            self.name_tries += 1;
            self.saved.name = store::new_name();
            self.save();
            self.relay_send(json!({ "t": "name", "name": self.saved.name }));
        } else {
            self.name_state = if why == "taken" { "taken" } else { "invalid" };
        }
        self.emit_status();
    }

    fn phone_frame(&mut self, conn: u64, d: &str) {
        let Ok(m) = serde_json::from_str::<Value>(d) else { return self.kick(conn) };
        let Some(c) = self.conns.get_mut(&conn) else { return };
        match &mut c.stage {
            Stage::Hello if m.get("t").and_then(Value::as_str) == Some("who") => self.who(conn),
            Stage::Hello => self.hello(conn, &m),
            Stage::Waiting { .. } => {}
            Stage::Ready { device, ch, .. } => {
                let device = device.clone();
                let opened: Result<Value, String> = m
                    .get("d")
                    .and_then(Value::as_str)
                    .filter(|_| m.get("t").and_then(Value::as_str) == Some("e"))
                    .ok_or_else(|| "not sealed".to_string())
                    .and_then(|s| ch.recv.open(s))
                    .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
                match opened {
                    Ok(msg) => self.app(conn, device, msg),
                    // Tampered, replayed or out of order: drop the connection (the phone reconnects).
                    Err(_) => self.kick(conn),
                }
            }
        }
    }

    fn drop_connections(&mut self) {
        let ready: Vec<u64> = self.conns.iter().filter(|(_, c)| !matches!(c.stage, Stage::Hello)).map(|(k, _)| *k).collect();
        self.conns.clear();
        self.uploads.clear();
        self.provisional.clear();
        self.name_wait = None;
        for conn in ready {
            self.emit(RemoteEvent::Disconnected { conn });
        }
    }

    fn set_status(&mut self, status: &'static str, error: Option<String>) {
        self.status = status;
        self.error = error;
        self.emit_status();
    }

    /// Settings changed: work out every connected phone's lock again.
    /// `keep_trust`: phones unlocked now stay trusted.
    fn relock_all(&mut self, keep_trust: bool) {
        let conns: Vec<u64> = self.conns.iter().filter(|(_, c)| matches!(c.stage, Stage::Ready { .. })).map(|(k, _)| *k).collect();
        for c in conns {
            if let Some(Conn { stage: Stage::Ready { trusted, lock, .. }, .. }) = self.conns.get_mut(&c) {
                *trusted = keep_trust && (*trusted || lock.is_none());
            }
            self.relock(c);
        }
        self.emit_status();
    }

    fn update_awake(&mut self) {
        let want = self.saved.enabled && self.saved.keep_awake;
        if want && self.awake.is_none() {
            self.awake = awake::Guard::start();
        } else if !want {
            self.awake = None;
        }
    }
}

/// The phone link (managed by Tauri).
#[derive(Clone)]
pub struct Remote {
    inner: Arc<Mutex<Inner>>,
}

fn host_name() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output() {
        let n = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if o.status.success() && !n.is_empty() {
            return n;
        }
    }
    #[cfg(windows)]
    if let Ok(n) = std::env::var("COMPUTERNAME") {
        return n;
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
            let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
            let n = String::from_utf8_lossy(&buf[..end]).trim().to_string();
            if !n.is_empty() {
                return n;
            }
        }
    }
    "This computer".into()
}

impl Remote {
    pub fn new(app_data: PathBuf, attachments: Option<Arc<attachments::Store>>) -> Self {
        let saved = store::load(&app_data);
        let inner = Inner {
            app_data,
            saved,
            status: "off",
            error: None,
            conns: HashMap::new(),
            ui: None,
            pairing: None,
            out: None,
            task: None,
            uploads: HashMap::new(),
            push_quiet: HashMap::new(),
            awake: None,
            host_name: host_name(),
            attachments,
            totp_pending: None,
            active: HashMap::new(),
            code_fails: HashMap::new(),
            provisional: HashMap::new(),
            re_fails: vec![],
            re_streak: 0,
            re_wait: 0,
            name_state: "pending",
            name_tries: 0,
            name_wait: None,
            alerts: vec![],
        };
        Self { inner: Arc::new(Mutex::new(inner)) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The UI's event channel (one per window load). Starts the link if it's on.
    pub fn attach(&self, ui: Channel<RemoteEvent>) -> RemoteView {
        let start = {
            let mut i = self.lock();
            i.ui = Some(ui);
            // A reloaded page knows nothing about connected phones: they reconnect.
            let ready: Vec<u64> = i.conns.iter().filter(|(_, c)| !matches!(c.stage, Stage::Hello)).map(|(k, _)| *k).collect();
            for c in ready {
                i.kick(c);
            }
            i.saved.enabled && i.task.is_none()
        };
        if start {
            self.restart();
        }
        self.view()
    }

    pub fn view(&self) -> RemoteView {
        self.lock().view()
    }

    /// The relay's address is fixed (store::relay_url); only on/off and keep-awake change.
    pub fn configure(&self, enabled: bool, keep_awake: bool) -> Result<RemoteView, String> {
        {
            let mut i = self.lock();
            i.saved.enabled = enabled;
            i.saved.relay = store::relay_url();
            i.saved.keep_awake = keep_awake;
            i.save();
        }
        self.restart();
        Ok(self.view())
    }

    /// Step 1 of the authenticator code: a new secret + QR code for the app.
    pub fn totp_start(&self) -> Result<TotpSetup, String> {
        let mut i = self.lock();
        let secret = twofa::new_totp_secret();
        let uri = twofa::totp_uri(&secret, &i.host_name);
        let svg = qr_svg(&uri)?;
        let text = twofa::totp_secret_text(&secret);
        i.totp_pending = Some(secret);
        Ok(TotpSetup { secret: text, uri, svg })
    }

    /// Step 2: the first code from the app turns it on (or replaces the old
    /// app's secret). Phones paired before keep working. It can't be turned
    /// off: every phone needs it.
    pub fn totp_enable(&self, code: &str) -> Result<RemoteView, String> {
        let mut i = self.lock();
        let secret = i.totp_pending.clone().ok_or("Start again: the setup expired.")?;
        let step = twofa::totp_check(&secret, code, now_ms(), 0).ok_or("That code isn't right. Check the time on this computer and your phone, and type the newest code.")?;
        i.saved.totp = Some(store::Totp { secret: b64(&secret), used: step });
        i.totp_pending = None;
        i.code_fails.clear();
        i.save();
        // Phones waiting to set it up themselves move on to typing its code.
        i.relock_all(true);
        Ok(i.view())
    }

    /// Phones that forgot Wren may (or may not) come back with the Wren id.
    pub fn set_reconnect(&self, on: bool) -> RemoteView {
        let mut i = self.lock();
        i.saved.reconnect = on;
        i.saved.reconnect_off_at = None;
        i.re_fails.clear();
        i.re_streak = 0;
        i.re_wait = 0;
        i.save();
        if !on {
            let conns: Vec<u64> = i.provisional.keys().copied().collect();
            for c in conns {
                i.deny(c, "noreconnect");
            }
        }
        i.emit_status();
        i.view()
    }

    /// A new readable name; the relay checks nobody else has it.
    pub async fn set_name(&self, raw: &str) -> Result<RemoteView, String> {
        let name = store::check_name(raw)?;
        let rx = {
            let mut i = self.lock();
            if name == i.saved.name && i.name_state == "ok" {
                return Ok(i.view());
            }
            if i.status != "online" {
                return Err(if i.saved.enabled { "Wren isn't connected to the relay right now. Try again in a moment." } else { "Turn the phone link on first: the relay checks that nobody else has the name." }.into());
            }
            let (tx, rx) = tokio::sync::oneshot::channel();
            i.name_wait = Some((name.clone(), tx));
            i.relay_send(json!({ "t": "name", "name": name }));
            rx
        };
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(r)) => r.map(|_| self.view()),
            _ => {
                self.lock().name_wait = None;
                Err("The relay didn't answer. It may need an update; try again later.".into())
            }
        }
    }

    /// Face ID / fingerprint on the phones. Phones connected now set it up right away.
    pub fn set_passkey_lock(&self, on: bool) -> RemoteView {
        let mut i = self.lock();
        i.saved.passkey_lock = on;
        i.save();
        // Phones in use now count as trusted (they were unlocked a moment ago).
        i.relock_all(true);
        i.view()
    }

    /// Forget a phone's passkey (e.g. it was deleted on the phone): it sets up a new one.
    pub fn reset_passkey(&self, id: &str) -> RemoteView {
        let mut i = self.lock();
        if let Some(d) = i.saved.devices.iter_mut().find(|d| d.id == id) {
            d.passkey = None;
        }
        i.save();
        i.relock_all(false);
        i.view()
    }

    /// (Re)connect to the relay with the current settings, or stop.
    pub fn restart(&self) {
        let mut i = self.lock();
        if let Some(t) = i.task.take() {
            t.abort();
        }
        i.out = None;
        i.drop_connections();
        i.update_awake();
        if !i.saved.enabled {
            i.pairing = None;
            i.set_status("off", None);
            return;
        }
        i.set_status("connecting", None);
        let me = self.clone();
        i.task = Some(tauri::async_runtime::spawn(async move { me.run().await }));
    }

    pub fn stop(&self) {
        let mut i = self.lock();
        if let Some(t) = i.task.take() {
            t.abort();
        }
        i.out = None;
        i.conns.clear();
        i.awake = None;
    }

    async fn run(self) {
        let mut wait = 1u64;
        loop {
            let (relay, room, key) = {
                let i = self.lock();
                (i.saved.relay.clone(), i.saved.room.clone(), i.saved.relay_key.clone())
            };
            let result = self.connect_once(&relay, &room, &key).await;
            let mut later = false;
            let online_before = {
                let mut i = self.lock();
                i.out = None;
                i.drop_connections();
                i.status == "online"
            };
            match result {
                Err(Fatal(e)) => {
                    self.lock().set_status("error", Some(e));
                    return;
                }
                Ok(Err(e)) => {
                    // Today's data is used up (or the relay is full): try again much later.
                    later = e.starts_with(LATER);
                    self.lock().set_status("offline", Some(e.trim_start_matches(LATER).to_string()));
                    if online_before {
                        wait = 1;
                    }
                }
                Ok(Ok(())) => {
                    self.lock().set_status("offline", Some("The relay closed the connection.".into()));
                    wait = 1;
                }
            }
            tokio::time::sleep(Duration::from_secs(if later { 15 * 60 } else { wait })).await;
            wait = (wait * 2).min(60);
            self.lock().set_status("connecting", None);
        }
    }

    async fn connect_once(&self, relay: &str, room: &str, key: &str) -> Result<Result<(), String>, Fatal> {
        let key = unb64(key).and_then(|k| crypto::secret_key(&k)).map_err(|_| Fatal("Wren's key for the relay is damaged. Use Settings → Reset Wren.".into()))?;
        let url = store::host_socket_url(relay);
        let ws = match tokio::time::timeout(Duration::from_secs(15), open_socket(&url)).await {
            Ok(Ok(ws)) => ws,
            Ok(Err(e)) => return Ok(Err(e)),
            Err(_) => return Ok(Err("The relay didn't answer.".into())),
        };
        let (mut tx, mut rx) = ws.split();
        // The relay sends a challenge; Wren signs it with its own key (no shared access key).
        let nonce = match relay_reply(&mut rx).await {
            Ok(v) if v.get("t").and_then(Value::as_str) == Some("hi") => v.get("n").and_then(Value::as_str).unwrap_or("").to_string(),
            Ok(_) => return Ok(Err("The relay answered something unexpected. It may need an update.".into())),
            Err(e) => return e,
        };
        if nonce.len() < 16 {
            return Ok(Err("The relay answered something unexpected. It may need an update.".into()));
        }
        let auth = json!({ "t": "auth", "v": 2, "pub": b64(&crypto::public_raw(&key)), "sig": crypto::relay_proof(&key, &nonce) }).to_string();
        if let Err(e) = tx.send(Message::text(auth)).await {
            return Ok(Err(e.to_string()));
        }
        match relay_reply(&mut rx).await {
            Ok(v) if v.get("t").and_then(Value::as_str) == Some("ok") => {
                if v.get("room").and_then(Value::as_str) != Some(room) {
                    return Ok(Err("The relay put this Wren in another room than its own.".into()));
                }
            }
            Ok(_) => return Ok(Err("The relay answered something unexpected.".into())),
            Err(e) => return e,
        }
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        {
            let mut i = self.lock();
            // Claim (or keep) Wren's readable name; the answer comes as a frame.
            i.name_tries = 0;
            if i.name_state != "ok" {
                i.name_state = "pending";
            }
            let _ = out_tx.send(json!({ "t": "name", "name": i.saved.name }).to_string());
            i.out = Some(out_tx);
            i.set_status("online", None);
        }
        let mut ping = tokio::time::interval(Duration::from_secs(25));
        ping.tick().await;
        loop {
            tokio::select! {
                frame = rx.next() => match frame {
                    Some(Ok(Message::Text(t))) => {
                        let alerts = {
                            let mut i = self.lock();
                            i.relay_frame(t.as_str());
                            std::mem::take(&mut i.alerts)
                        };
                        for (title, body, except) in alerts {
                            self.alert(&title, &body, &except);
                        }
                    }
                    Some(Ok(Message::Close(Some(f)))) if u16::from(f.code) == 4000 => {
                        return Ok(Err("Another copy of Wren connected with the same phone link.".into()));
                    }
                    Some(Ok(Message::Close(_))) | None => return Ok(Ok(())),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Ok(Err(e.to_string())),
                },
                out = out_rx.recv() => {
                    let Some(text) = out else { return Ok(Ok(())) };
                    if let Err(e) = tx.send(Message::text(text)).await { return Ok(Err(e.to_string())); }
                },
                _ = ping.tick() => {
                    if let Err(e) = tx.send(Message::Ping(Vec::new().into())).await { return Ok(Err(e.to_string())); }
                }
            }
        }
    }

    pub fn pair(&self) -> Result<PairCode, String> {
        let mut i = self.lock();
        if !i.saved.enabled {
            return Err("Turn the phone link on first.".into());
        }
        let secret = random::<32>().to_vec();
        let until = now_ms() + PAIR_MS;
        let host_pub = b64(&crypto::public_raw(&i.host_secret()?));
        let url = format!("{}/#p={}.{}.{}", i.saved.relay, i.saved.room, host_pub, b64(&secret));
        i.pairing = Some((secret, until));
        i.emit_status();
        let svg = qr_svg(&url)?;
        Ok(PairCode { url, svg, expires_at: until })
    }

    pub fn cancel_pairing(&self) {
        let mut i = self.lock();
        i.pairing = None;
        i.emit_status();
    }

    /// The person on this computer allowed (or refused) a new phone, or a
    /// locked phone that asked to get in without Face ID / code.
    pub fn confirm(&self, conn: u64, allow: bool) -> Result<(), String> {
        let mut i = self.lock();
        if let Some(Conn { stage: Stage::Ready { device, lock: Some(Lock::Asking), trusted, .. }, .. }) = i.conns.get_mut(&conn) {
            let device = device.clone();
            if allow {
                *trusted = true;
            }
            let Some(d) = i.saved.devices.iter().find(|d| d.id == device).cloned() else { return Ok(()) };
            if allow {
                i.relock(conn);
            } else {
                i.set_lock(conn, &d, Some(Lock::Ask), Some("Refused on the computer."));
            }
            return Ok(());
        }
        let Some(Conn { stage: Stage::Waiting { device, nonce }, .. }) = i.conns.get(&conn) else {
            return Err("That phone is no longer waiting.".into());
        };
        let (device, nonce) = (device.clone(), nonce.clone());
        if !allow {
            i.deny(conn, "declined");
            i.emit_status();
            return Ok(());
        }
        i.saved.devices.retain(|d| d.id != device.id);
        i.saved.devices.push(device.clone());
        i.saved.repair_note = false;
        i.save();
        i.accept(conn, &device, &nonce, true);
        Ok(())
    }

    pub fn remove_device(&self, id: &str) {
        let mut i = self.lock();
        i.saved.devices.retain(|d| d.id != id);
        i.save();
        let conns: Vec<u64> = i
            .conns
            .iter()
            .filter(|(_, c)| matches!(&c.stage, Stage::Ready { device, .. } if device == id))
            .map(|(k, _)| *k)
            .collect();
        for c in conns {
            i.deny(c, "removed");
        }
        i.emit_status();
    }

    pub fn rename_device(&self, id: &str, name: &str) -> Result<(), String> {
        let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
        if name.is_empty() {
            return Err("Enter a name.".into());
        }
        let mut i = self.lock();
        let d = i.saved.devices.iter_mut().find(|d| d.id == id).ok_or("unknown phone")?;
        d.name = name;
        i.save();
        i.emit_status();
        Ok(())
    }

    /// An app message to one phone, or to every connected phone (`conn` = None).
    pub fn send(&self, conn: Option<u64>, msg: &Value) -> Result<(), String> {
        let mut i = self.lock();
        match conn {
            Some(c) => i.seal(c, msg),
            None => {
                let ready: Vec<u64> = i.conns.iter().filter(|(_, c)| matches!(c.stage, Stage::Ready { lock: None, .. })).map(|(k, _)| *k).collect();
                for c in ready {
                    i.seal(c, msg)?;
                }
                Ok(())
            }
        }
    }

    /// A security note to every phone with notifications on (whatever kinds it
    /// chose), except `except`.
    fn alert(&self, title: &str, body: &str, except: &str) {
        let (targets, vapid, subject) = {
            let i = self.lock();
            let targets: Vec<(String, push::Subscription)> = i.saved.devices.iter().filter(|d| d.id != except).filter_map(|d| d.push.clone().map(|s| (d.id.clone(), s))).collect();
            let Ok(vapid) = unb64(&i.saved.vapid_key).and_then(|k| crypto::secret_key(&k)) else { return };
            (targets, vapid, i.saved.relay.clone())
        };
        self.send_push(targets, vapid, subject, json!({ "title": title, "body": body.chars().take(240).collect::<String>(), "tag": "wren-security" }));
    }

    /// Push to phones that want this kind and don't have Wren on screen.
    pub fn push(&self, kind: &str, title: &str, body: &str, tag: &str) {
        let (targets, vapid, subject) = {
            let mut i = self.lock();
            if !i.saved.enabled {
                return;
            }
            let visible: Vec<String> = i
                .conns
                .values()
                .filter(|c| c.visible)
                .filter_map(|c| match &c.stage {
                    Stage::Ready { device, .. } => Some(device.clone()),
                    _ => None,
                })
                .collect();
            let now = now_ms();
            let mut targets = vec![];
            for d in &i.saved.devices {
                let Some(sub) = &d.push else { continue };
                if !d.push_kinds.iter().any(|k| k == kind) || visible.contains(&d.id) {
                    continue;
                }
                targets.push((d.id.clone(), sub.clone()));
            }
            targets.retain(|(id, _)| {
                let k = format!("{id}|{tag}|{kind}");
                let quiet = now.saturating_sub(*i.push_quiet.get(&k).unwrap_or(&0)) < PUSH_QUIET_MS;
                if !quiet {
                    i.push_quiet.insert(k, now);
                }
                !quiet
            });
            let Ok(vapid) = unb64(&i.saved.vapid_key).and_then(|k| crypto::secret_key(&k)) else { return };
            (targets, vapid, i.saved.relay.clone())
        };
        if targets.is_empty() {
            return;
        }
        let payload = json!({
            "title": title.chars().take(120).collect::<String>(),
            "body": body.chars().take(240).collect::<String>(),
            "tag": tag,
        });
        self.send_push(targets, vapid, subject, payload);
    }

    fn send_push(&self, targets: Vec<(String, push::Subscription)>, vapid: p256::SecretKey, subject: String, payload: Value) {
        if targets.is_empty() {
            return;
        }
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let client = http_client();
            for (id, sub) in targets {
                match push::send(&client, &vapid, &subject, &sub, &payload).await {
                    push::Outcome::Sent => {}
                    push::Outcome::Gone => {
                        let mut i = me.lock();
                        if let Some(d) = i.saved.devices.iter_mut().find(|d| d.id == id) {
                            d.push = None;
                        }
                        i.save();
                        i.emit_status();
                    }
                    push::Outcome::Failed(e) => eprintln!("wren: push to a phone failed: {e}"),
                }
            }
        });
    }
}

/// Something retrying won't fix (blocked, a damaged key): stop.
struct Fatal(String);

/// Marks errors after which Wren waits 15 minutes before trying again.
const LATER: &str = "\u{1}";

type Incoming = futures_util::stream::SplitStream<Socket>;

/// The relay's next handshake frame, or what to do when it closed instead.
async fn relay_reply(rx: &mut Incoming) -> Result<Value, Result<Result<(), String>, Fatal>> {
    match tokio::time::timeout(Duration::from_secs(15), rx.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<Value>(t.as_str()).map_err(|_| Ok(Err("The relay sent something unreadable.".into()))),
        Ok(Some(Ok(Message::Close(Some(f))))) => Err(match u16::from(f.code) {
            4001 => Err(Fatal("The relay didn't accept this Wren's key. Make sure Wren is up to date.".into())),
            4007 => Err(Fatal("This computer was blocked on the phone relay. Ask the relay's owner, and give them this Wren id (Phone window).".into())),
            4006 => Ok(Err(format!("{LATER}This computer used its phone-link data for today. It works again after midnight UTC."))),
            4005 => Ok(Err(format!("{LATER}The phone relay is full right now. Wren tries again in 15 minutes."))),
            4008 => Ok(Err(format!("{LATER}Too many computers on this network use the phone relay. Wren tries again in 15 minutes."))),
            _ => Ok(Err(format!("The relay closed the connection: {}", f.reason))),
        }),
        Ok(Some(Err(e))) => Err(Ok(Err(e.to_string()))),
        Ok(_) => Err(Ok(Err("The relay closed the connection.".into()))),
        Err(_) => Err(Ok(Err("The relay didn't answer.".into()))),
    }
}

fn qr_svg(text: &str) -> Result<String, String> {
    Ok(qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#17181c"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

fn http_client() -> reqwest::Client {
    let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default()
}

type Socket = tokio_tungstenite::WebSocketStream<Box<dyn Stream>>;
trait Stream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Stream for T {}

/// TCP (+ TLS checked against the system's trusted certificates) + WebSocket.
async fn open_socket(url: &str) -> Result<Socket, String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("wss://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("ws://") {
        (false, r)
    } else {
        return Err("bad relay address".into());
    };
    let authority = rest.split('/').next().unwrap_or("");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !h.is_empty() => (h, p.parse::<u16>().map_err(|e| e.to_string())?),
        _ => (authority, if tls { 443 } else { 80 }),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let tcp = tokio::net::TcpStream::connect((host, port)).await.map_err(|e| format!("Couldn't reach the relay: {e}"))?;
    tcp.set_nodelay(true).ok();
    let stream: Box<dyn Stream> = if tls {
        use rustls_platform_verifier::BuilderVerifierExt;
        use tokio_rustls::rustls;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_platform_verifier()
            .map_err(|e| e.to_string())?
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
        let s = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.map_err(|e| format!("Secure connection to the relay failed: {e}"))?;
        Box::new(s)
    } else {
        Box::new(tcp)
    };
    let (ws, _) = tokio_tungstenite::client_async(url, stream).await.map_err(|e| format!("The relay refused the connection: {e}"))?;
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_remote() -> (Remote, mpsc::UnboundedReceiver<String>) {
        let dir = std::env::temp_dir().join(format!("wren-remote-t-{}", b64(&random::<6>())));
        let r = Remote::new(dir, None);
        let (tx, rx) = mpsc::unbounded_channel();
        {
            let mut i = r.lock();
            i.saved.enabled = true;
            i.saved.totp = Some(store::Totp { secret: b64(&twofa::new_totp_secret()), used: 0 });
            i.out = Some(tx);
        }
        (r, rx)
    }

    /// The current code of the computer's authenticator (one not used yet).
    fn code_now(r: &Remote) -> String {
        let i = r.lock();
        let t = i.saved.totp.as_ref().unwrap();
        let step = (now_ms() / 1000 / 30).max(t.used + 1);
        twofa::totp_code(&unb64(&t.secret).unwrap(), step)
    }

    /// The phone's side of the handshake, as phone/src/protocol.ts does it.
    struct Phone {
        key: p256::SecretKey,
        nonce: [u8; 16],
        id: String,
    }

    impl Phone {
        fn new() -> Self {
            Self { key: crypto::secret_key(&crypto::new_secret()).unwrap(), nonce: random::<16>(), id: "phone-abc123".into() }
        }
        fn hello(&self, secret: Option<&[u8]>) -> String {
            let pubk = crypto::public_raw(&self.key);
            let mut m = json!({ "t": "hello", "v": 1, "dev": self.id, "pub": b64(&pubk), "n": b64(&self.nonce), "name": "Test phone" });
            if let Some(s) = secret {
                m["mac"] = json!(b64(&crypto::pair_proof(s, &pubk, &self.nonce)));
            }
            m.to_string()
        }
    }

    fn frames(rx: &mut mpsc::UnboundedReceiver<String>) -> Vec<Value> {
        let mut out = vec![];
        while let Ok(f) = rx.try_recv() {
            out.push(serde_json::from_str(&f).unwrap());
        }
        out
    }

    fn inner_msg(f: &Value) -> Value {
        serde_json::from_str(f["d"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn pairing_needs_the_qr_secret_and_a_yes() {
        let (r, mut rx) = test_remote();
        let code = r.pair().unwrap();
        assert!(code.svg.contains("<svg") && code.svg.contains("<path"), "QR code is an SVG drawing");
        assert!(code.url.starts_with("/#p=") || code.url.contains("/#p="));
        let secret = unb64(code.url.rsplit('.').next().unwrap()).unwrap();
        let host_pub = {
            let i = r.lock();
            i.host_secret().unwrap().public_key()
        };
        // A phone without the secret is refused.
        let stranger = Phone::new();
        r.lock().relay_frame(&json!({ "t": "open", "c": 1 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 1, "d": stranger.hello(Some(&random::<32>())) }).to_string());
        let f = frames(&mut rx);
        assert_eq!(inner_msg(&f[0])["t"], "deny");
        assert_eq!(f[1]["t"], "kick");

        // The right secret: waits for the person on the computer.
        let phone = Phone::new();
        r.lock().relay_frame(&json!({ "t": "open", "c": 2 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 2, "d": phone.hello(Some(&secret)) }).to_string());
        assert_eq!(inner_msg(&frames(&mut rx)[0])["t"], "wait");
        // The QR code can't be used twice.
        let other = Phone { id: "phone-other1".into(), ..Phone::new() };
        r.lock().relay_frame(&json!({ "t": "open", "c": 3 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 3, "d": other.hello(Some(&secret)) }).to_string());
        assert_eq!(inner_msg(&frames(&mut rx)[0])["why"], "expired");

        r.confirm(2, true).unwrap();
        let f = frames(&mut rx);
        let welcome = inner_msg(&f[0]);
        assert_eq!(welcome["t"], "welcome");
        let nh = unb64(welcome["n"].as_str().unwrap()).unwrap();
        let mut ch = crypto::Channel::phone(&phone.key, &host_pub, &phone.nonce, &nh);
        let sealed = inner_msg(&f[1]);
        let ready: Value = serde_json::from_slice(&ch.recv.open(sealed["d"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(ready["t"], "ready");
        assert_eq!(ready["device"]["id"], "phone-abc123");
        assert_eq!(r.view().devices.len(), 1);
        assert!(r.view().devices[0].connected);

        // Later connections need no QR code, only the same key.
        r.lock().relay_frame(&json!({ "t": "open", "c": 4 }).to_string());
        let again = Phone { key: phone.key.clone(), nonce: random::<16>(), id: phone.id.clone() };
        r.lock().relay_frame(&json!({ "t": "msg", "c": 4, "d": again.hello(None) }).to_string());
        assert_eq!(inner_msg(&frames(&mut rx)[0])["t"], "welcome");
        // Same id, another key: refused.
        let fake = Phone { id: phone.id.clone(), ..Phone::new() };
        r.lock().relay_frame(&json!({ "t": "open", "c": 5 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 5, "d": fake.hello(None) }).to_string());
        assert_eq!(inner_msg(&frames(&mut rx)[0])["why"], "unknown");

        // Removing the phone closes its connections.
        r.remove_device(&phone.id);
        assert!(frames(&mut rx).iter().any(|f| f["t"] == "kick" && f["c"] == 4));
        assert!(r.view().devices.is_empty());
    }

    /// Real relay (Node) + Wren's side + the phone's WebCrypto code (Node):
    /// `WREN_RELAY_E2E=1 cargo test real_relay_round_trip -- --nocapture`
    /// (needs `npm install` in relay/).
    #[test]
    fn real_relay_round_trip() {
        if std::env::var("WREN_RELAY_E2E").is_err() {
            return;
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let port = 18000 + (random::<2>()[0] as u16) * 4;
        let blocked = std::env::temp_dir().join(format!("wren-blocked-{}", b64(&random::<6>())));
        std::fs::write(&blocked, "").unwrap();
        let mut relay = std::process::Command::new("node")
            .args(["--experimental-strip-types", "--no-warnings", "relay/src/node.ts"])
            .current_dir(&root)
            .env("PORT", port.to_string())
            .env("WREN_RELAY_BLOCKED", &blocked)
            .env("WREN_RELAY_BLOCK_CHECK_MS", "500")
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let base = format!("http://127.0.0.1:{port}");
        // SAFETY: this test runs on its own (WREN_RELAY_E2E), before any thread reads it.
        unsafe { std::env::set_var("WREN_RELAY_URL", &base) };

        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        tauri::async_runtime::set(rt.handle().clone());
        let dir = std::env::temp_dir().join(format!("wren-remote-e2e-{}", b64(&random::<6>())));
        let r = Remote::new(dir.clone(), Some(Arc::new(attachments::Store::new(&dir))));
        let (ev_tx, ev_rx) = std::sync::mpsc::channel::<Value>();
        r.attach(Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(s) = body {
                let _ = ev_tx.send(serde_json::from_str(&s).unwrap());
            }
            Ok(())
        }));
        let wait_status = |want: &str| loop {
            let ev = ev_rx.recv_timeout(Duration::from_secs(10)).expect("no status");
            if ev["kind"] == "status" && ev["view"]["status"] == want {
                return ev;
            }
        };
        // No access key: Wren proves its room with its own key.
        r.configure(true, false).unwrap();
        let online = wait_status("online");
        assert_eq!(online["view"]["relay"], base);
        // The relay's owner blocks this Wren: it stops and says so.
        std::fs::write(&blocked, format!("# test\n{}\n", online["view"]["room"].as_str().unwrap())).unwrap();
        let err = wait_status("error");
        assert!(err["view"]["error"].as_str().unwrap().contains("blocked"), "{err}");
        std::fs::write(&blocked, "").unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        r.configure(true, false).unwrap();
        wait_status("online");

        let code = r.pair().unwrap();
        let mut phone = std::process::Command::new("node")
            .args(["--experimental-strip-types", "--no-warnings", "phone/test/e2e-phone.ts", &base, &code.url])
            .current_dir(&root)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // Play the UI: allow the new phone, answer its pings.
        let deadline = std::time::Instant::now() + Duration::from_secs(200);
        loop {
            if let Ok(Some(_)) = phone.try_wait() {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the phone test took too long");
            let Ok(ev) = ev_rx.recv_timeout(Duration::from_millis(200)) else { continue };
            match ev["kind"].as_str() {
                Some("pair_request") => {
                    assert_eq!(ev["name"], "Node test phone");
                    r.confirm(ev["conn"].as_u64().unwrap(), true).unwrap();
                }
                Some("request") if ev["msg"]["op"] == "ping" => {
                    let reply = json!({ "t": "res", "id": ev["msg"]["id"], "ok": true, "data": { "echo": ev["msg"]["text"] } });
                    r.send(ev["conn"].as_u64(), &reply).unwrap();
                }
                _ => {}
            }
        }
        let out = phone.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        println!("{text}");
        relay.kill().ok();
        relay.wait().ok();
        r.stop();
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_file(&blocked).ok();
        assert!(text.trim_end().ends_with("ALL OK"), "phone test failed:\n{text}");
    }

    #[test]
    fn tampered_boxes_close_the_connection_and_uploads_arrive() {
        let (r, mut rx) = test_remote();
        let phone = Phone::new();
        let device = Device { id: phone.id.clone(), name: "P".into(), key: b64(&crypto::public_raw(&phone.key)), added_at: 0, last_seen: 0, push: None, push_kinds: vec![], needs_code: false, passkey: None, face_offered: true };
        let dir = r.lock().app_data.clone();
        r.lock().attachments = Some(Arc::new(attachments::Store::new(&dir)));
        r.lock().saved.devices.push(device);
        r.lock().relay_frame(&json!({ "t": "open", "c": 7 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 7, "d": phone.hello(None) }).to_string());
        let f = frames(&mut rx);
        let nh = unb64(inner_msg(&f[0])["n"].as_str().unwrap()).unwrap();
        let host_pub = r.lock().host_secret().unwrap().public_key();
        let mut ch = crypto::Channel::phone(&phone.key, &host_pub, &phone.nonce, &nh);
        ch.recv.open(inner_msg(&f[1])["d"].as_str().unwrap()).unwrap();

        let send = |ch: &mut crypto::Channel, m: Value| {
            let d = json!({ "t": "e", "d": ch.send.seal(m.to_string().as_bytes()) }).to_string();
            r.lock().relay_frame(&json!({ "t": "msg", "c": 7, "d": d }).to_string());
        };
        let data = b"a,b\n1,2\n";
        send(&mut ch, json!({ "t": "req", "id": 1, "op": "upload", "u": "x1", "name": "t.csv", "size": data.len(), "last": false, "data": b64(&data[..4]) }));
        send(&mut ch, json!({ "t": "req", "id": 2, "op": "upload", "u": "x1", "last": true, "data": b64(&data[4..]) }));
        let res: Vec<Value> = frames(&mut rx).iter().map(|f| serde_json::from_slice(&ch.recv.open(inner_msg(f)["d"].as_str().unwrap()).unwrap()).unwrap()).collect();
        assert_eq!(res[1]["ok"], true, "{res:?}");
        let path = res[1]["data"]["path"].as_str().unwrap();
        assert_eq!(std::fs::read(path).unwrap(), data);

        // A box the relay sends a second time (a replay) drops the connection.
        let boxed = json!({ "t": "e", "d": ch.send.seal(br#"{"op":"visible","on":true}"#) }).to_string();
        let frame = json!({ "t": "msg", "c": 7, "d": boxed }).to_string();
        r.lock().relay_frame(&frame);
        assert!(r.lock().conns[&7].visible);
        r.lock().relay_frame(&frame);
        assert!(frames(&mut rx).iter().any(|f| f["t"] == "kick"));
        assert!(!r.lock().conns.contains_key(&7));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn authenticator_code_and_face_id_lock_a_phone_until_checked() {
        use p256::ecdsa::signature::Signer;
        use sha2::Digest;
        let (r, mut rx) = test_remote();
        let totp = twofa::new_totp_secret();
        {
            let mut i = r.lock();
            i.saved.relay = "https://remote.example.com".into();
            i.saved.totp = Some(store::Totp { secret: b64(&totp), used: 0 });
            i.saved.passkey_lock = true;
        }
        let host_pub = r.lock().host_secret().unwrap().public_key();
        let phone = Phone::new();
        let code = r.pair().unwrap();
        let secret = unb64(code.url.rsplit('.').next().unwrap()).unwrap();
        r.lock().relay_frame(&json!({ "t": "open", "c": 1 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 1, "d": phone.hello(Some(&secret)) }).to_string());
        frames(&mut rx);
        r.confirm(1, true).unwrap();
        let f = frames(&mut rx);
        let nh = unb64(inner_msg(&f[0])["n"].as_str().unwrap()).unwrap();
        let mut ch = crypto::Channel::phone(&phone.key, &host_pub, &phone.nonce, &nh);
        let open = |ch: &mut crypto::Channel, f: &[Value]| -> Vec<Value> {
            f.iter().filter(|f| f["t"] == "msg").map(|f| serde_json::from_slice(&ch.recv.open(inner_msg(f)["d"].as_str().unwrap()).unwrap()).unwrap()).collect()
        };
        let got = open(&mut ch, &f[1..]);
        assert_eq!(got[0]["t"], "ready");
        assert_eq!((got[1]["t"].as_str(), got[1]["need"].as_str()), (Some("lock"), Some("code")), "new phone: code first");
        assert!(r.view().devices[0].locked);
        let send = |ch: &mut crypto::Channel, c: u64, m: Value| {
            let d = json!({ "t": "e", "d": ch.send.seal(m.to_string().as_bytes()) }).to_string();
            r.lock().relay_frame(&json!({ "t": "msg", "c": c, "d": d }).to_string());
        };
        // Nothing else gets through, and Wren's updates don't reach it.
        send(&mut ch, 1, json!({ "t": "req", "id": 1, "op": "watch", "slot": 0 }));
        assert!(r.send(None, &json!({ "t": "app" })).is_ok());
        assert!(r.send(Some(1), &json!({ "t": "app" })).is_err());
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!(got.len(), 1);
        assert!(got[0]["error"].as_str().unwrap().contains("Unlock"));
        // A wrong code, then the right one.
        send(&mut ch, 1, json!({ "t": "req", "id": 2, "op": "unlock_code", "code": "000000" }));
        let right = twofa::totp_code(&totp, now_ms() / 1000 / 30);
        let right = if right == "000000" { twofa::totp_code(&totp, now_ms() / 1000 / 30 + 1) } else { right };
        send(&mut ch, 1, json!({ "t": "req", "id": 3, "op": "unlock_code", "code": right }));
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!(got[0]["ok"], false);
        assert_eq!(got[1]["ok"], true);
        assert_eq!(got[2]["need"], "register", "then Face ID is set up");
        assert!(!r.lock().saved.devices[0].needs_code);
        let challenge = unb64(got[2]["challenge"].as_str().unwrap()).unwrap();
        assert_eq!(got[2]["rp"], "remote.example.com");

        // The phone page makes a passkey (as WebAuthn would) and sends its public key.
        let pk = crypto::secret_key(&crypto::new_secret()).unwrap();
        let auth = |flags: u8| {
            let mut a = sha2::Sha256::digest(b"remote.example.com").to_vec();
            a.push(flags);
            a.extend_from_slice(&[0, 0, 0, 1]);
            a
        };
        let client = |kind: &str, ch: &[u8]| format!(r#"{{"type":"{kind}","challenge":"{}","origin":"https://remote.example.com"}}"#, b64(ch)).into_bytes();
        send(&mut ch, 1, json!({ "t": "req", "id": 4, "op": "passkey_register", "cred": "cred-1", "pub": b64(&crypto::public_raw(&pk)), "client": b64(&client("webauthn.create", &challenge)), "auth": b64(&auth(0x45)) }));
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!(got[0]["ok"], true, "{got:?}");
        assert_eq!(got[1]["t"], "unlocked");
        assert!(r.lock().saved.devices[0].passkey.is_some());
        assert!(r.send(Some(1), &json!({ "t": "app" })).is_ok());
        open(&mut ch, &frames(&mut rx));

        // Away for a while (page hidden), then back: Face ID again.
        send(&mut ch, 1, json!({ "t": "req", "id": 0, "op": "visible", "on": false }));
        r.lock().active.insert(phone.id.clone(), now_ms() - AWAY_MS - 1000);
        send(&mut ch, 1, json!({ "t": "req", "id": 0, "op": "visible", "on": true }));
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!((got[0]["need"].as_str(), got[0]["cred"].as_str()), (Some("unlock"), Some("cred-1")));
        let challenge = unb64(got[0]["challenge"].as_str().unwrap()).unwrap();
        let sign = |ch: &[u8], flags: u8| {
            let c = client("webauthn.get", ch);
            let a = auth(flags);
            let mut signed = a.clone();
            signed.extend_from_slice(&sha2::Sha256::digest(&c));
            let sig: p256::ecdsa::Signature = p256::ecdsa::SigningKey::from(&pk).sign(&signed);
            (c, a, sig.to_der().as_bytes().to_vec())
        };
        // Without "user verified" it doesn't count; the challenge is new afterwards.
        let (c, a, sg) = sign(&challenge, 0x01);
        send(&mut ch, 1, json!({ "t": "req", "id": 5, "op": "passkey_unlock", "cred": "cred-1", "client": b64(&c), "auth": b64(&a), "sig": b64(&sg) }));
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!(got[0]["ok"], false);
        let challenge2 = unb64(got[1]["challenge"].as_str().unwrap()).unwrap();
        assert_ne!(challenge2, challenge);
        let (c, a, sg) = sign(&challenge, 0x05);
        send(&mut ch, 1, json!({ "t": "req", "id": 6, "op": "passkey_unlock", "cred": "cred-1", "client": b64(&c), "auth": b64(&a), "sig": b64(&sg) }));
        assert_eq!(open(&mut ch, &frames(&mut rx))[0]["ok"], false, "an old challenge can't be used again");
        let challenge3 = {
            // (the failed try above made another new challenge)
            let i = r.lock();
            match &i.conns[&1].stage {
                Stage::Ready { lock: Some(Lock::Unlock(c)), .. } => c.clone(),
                _ => panic!("still locked"),
            }
        };
        let (c, a, sg) = sign(&challenge3, 0x05);
        send(&mut ch, 1, json!({ "t": "req", "id": 7, "op": "passkey_unlock", "cred": "cred-1", "client": b64(&c), "auth": b64(&a), "sig": b64(&sg) }));
        let got = open(&mut ch, &frames(&mut rx));
        assert_eq!((got[0]["ok"].as_bool(), got[1]["t"].as_str()), (Some(true), Some("unlocked")));

        // Or: ask the person on this computer. A no keeps it locked, a yes lets it in.
        r.lock().active.insert(phone.id.clone(), now_ms() - AWAY_MS - 1000);
        r.lock().relay_frame(&json!({ "t": "open", "c": 2 }).to_string());
        let again = Phone { key: phone.key.clone(), nonce: random::<16>(), id: phone.id.clone() };
        r.lock().relay_frame(&json!({ "t": "msg", "c": 2, "d": again.hello(None) }).to_string());
        let f = frames(&mut rx);
        let nh = unb64(inner_msg(&f[0])["n"].as_str().unwrap()).unwrap();
        let mut ch2 = crypto::Channel::phone(&again.key, &host_pub, &again.nonce, &nh);
        let got = open(&mut ch2, &f[1..]);
        assert_eq!(got[1]["need"], "unlock");
        send(&mut ch2, 2, json!({ "t": "req", "id": 1, "op": "unlock_ask" }));
        assert_eq!(open(&mut ch2, &frames(&mut rx))[1]["need"], "asking");
        r.confirm(2, false).unwrap();
        let got = open(&mut ch2, &frames(&mut rx));
        assert_eq!((got[0]["need"].as_str(), got[0]["error"].as_str()), (Some("ask"), Some("Refused on the computer.")));
        send(&mut ch2, 2, json!({ "t": "req", "id": 2, "op": "unlock_ask" }));
        open(&mut ch2, &frames(&mut rx));
        r.confirm(2, true).unwrap();
        assert_eq!(open(&mut ch2, &frames(&mut rx))[0]["t"], "unlocked");

        // Face ID lock off (the code can't be turned off): nothing to unlock any more.
        r.set_passkey_lock(false);
        r.lock().active.clear();
        r.lock().relay_frame(&json!({ "t": "open", "c": 3 }).to_string());
        let third = Phone { key: phone.key.clone(), nonce: random::<16>(), id: phone.id.clone() };
        r.lock().relay_frame(&json!({ "t": "msg", "c": 3, "d": third.hello(None) }).to_string());
        let f = frames(&mut rx);
        assert_eq!(f.iter().filter(|f| f["t"] == "msg" && f["c"] == 3).count(), 2, "welcome + ready, no lock");
        assert!(!r.view().devices[0].locked);
        std::fs::remove_dir_all(r.lock().app_data.clone()).ok();
    }

    /// Opens a sealed channel for a phone that knows Wren's key; returns the frames after `welcome`.
    fn connect_phone(r: &Remote, rx: &mut mpsc::UnboundedReceiver<String>, c: u64, phone: &Phone, hello: String) -> (crypto::Channel, Vec<Value>) {
        r.lock().relay_frame(&json!({ "t": "open", "c": c }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": c, "d": hello }).to_string());
        let f = frames(rx);
        let welcome = inner_msg(&f[0]);
        assert_eq!(welcome["t"], "welcome", "{f:?}");
        let host_pub = r.lock().host_secret().unwrap().public_key();
        let mut ch = crypto::Channel::phone(&phone.key, &host_pub, &phone.nonce, &unb64(welcome["n"].as_str().unwrap()).unwrap());
        let got = open_all(&mut ch, &f[1..]);
        (ch, got)
    }

    fn open_all(ch: &mut crypto::Channel, f: &[Value]) -> Vec<Value> {
        f.iter().filter(|f| f["t"] == "msg").map(|f| serde_json::from_slice(&ch.recv.open(inner_msg(f)["d"].as_str().unwrap()).unwrap()).unwrap()).collect()
    }

    fn send_req(r: &Remote, ch: &mut crypto::Channel, c: u64, m: Value) {
        let d = json!({ "t": "e", "d": ch.send.seal(m.to_string().as_bytes()) }).to_string();
        r.lock().relay_frame(&json!({ "t": "msg", "c": c, "d": d }).to_string());
    }

    #[test]
    fn the_first_phone_sets_up_the_code_and_face_id_is_offered_once() {
        let (r, mut rx) = test_remote();
        r.lock().saved.totp = None;
        // A phone paired before the code was needed (Wren 0.3.4).
        let old = Phone::new();
        r.lock().saved.devices.push(Device { id: old.id.clone(), name: "Old".into(), key: b64(&crypto::public_raw(&old.key)), added_at: 1, last_seen: 1, push: None, push_kinds: vec![], needs_code: false, passkey: None, face_offered: false });
        let (mut ch, got) = connect_phone(&r, &mut rx, 1, &old, old.hello(None));
        assert_eq!(got[0]["t"], "ready");
        assert_eq!(got[0]["wren"]["code"], crypto::wren_code(&r.lock().saved.room));
        assert_eq!(got[1]["need"], "setup", "asked once to set up the code (no skipping)");
        let uri = got[1]["totp"]["uri"].as_str().unwrap();
        assert!(uri.starts_with("otpauth://totp/Wren:"));
        let text: String = got[1]["totp"]["secret"].as_str().unwrap().split(' ').collect();
        let secret = data_encoding::BASE32_NOPAD.decode(text.as_bytes()).unwrap();
        // Anything else is refused until then; a relock keeps the same secret.
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 1, "op": "watch", "slot": 0 }));
        r.lock().relock(1);
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!((got.len(), got[0]["ok"].as_bool()), (1, Some(false)), "refused; the same step isn't sent again");
        assert!(matches!(&r.lock().conns[&1].stage, Stage::Ready { lock: Some(Lock::Setup(s)), .. } if *s == secret), "same secret");
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 2, "op": "totp_setup", "code": "000000" }));
        let right = twofa::totp_code(&secret, now_ms() / 1000 / 30);
        let right = if right == "000000" { twofa::totp_code(&secret, now_ms() / 1000 / 30 + 1) } else { right };
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 3, "op": "totp_setup", "code": right }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!((got[0]["ok"].as_bool(), got[1]["ok"].as_bool()), (Some(false), Some(true)), "{got:?}");
        assert!(r.lock().saved.totp.is_some());
        assert_eq!(got[2]["need"], "offer", "then Face ID, once");
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 4, "op": "passkey_skip" }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!((got[0]["ok"].as_bool(), got[1]["t"].as_str()), (Some(true), Some("unlocked")));
        assert!(r.lock().saved.devices[0].face_offered);
        // Settings → Set up Face ID offers it again.
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 5, "op": "face_setup" }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!(got[1]["need"], "offer");
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 6, "op": "passkey_skip" }));
        frames(&mut rx);

        // A new phone paired now types the code (no setup again).
        let code = r.pair().unwrap();
        let secret2 = unb64(code.url.rsplit('.').next().unwrap()).unwrap();
        let new = Phone { id: "phone-new123".into(), ..Phone::new() };
        r.lock().relay_frame(&json!({ "t": "open", "c": 2 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 2, "d": new.hello(Some(&secret2)) }).to_string());
        frames(&mut rx);
        r.confirm(2, true).unwrap();
        let f = frames(&mut rx);
        let host_pub = r.lock().host_secret().unwrap().public_key();
        let mut ch2 = crypto::Channel::phone(&new.key, &host_pub, &new.nonce, &unb64(inner_msg(&f[0])["n"].as_str().unwrap()).unwrap());
        assert_eq!(open_all(&mut ch2, &f[1..])[1]["need"], "code");
        std::fs::remove_dir_all(r.lock().app_data.clone()).ok();
    }

    #[test]
    fn a_phone_that_forgot_wren_comes_back_with_the_wren_id() {
        use p256::ecdsa::signature::Verifier;
        let (r, mut rx) = test_remote();
        let old = Phone::new();
        r.lock().saved.devices.push(Device { id: old.id.clone(), name: "Vakhim's iPhone".into(), key: b64(&crypto::public_raw(&old.key)), added_at: 5, last_seen: 9, push: None, push_kinds: vec!["approval".into()], needs_code: false, passkey: None, face_offered: true });

        // It only knows the room: Wren says who it is, signed with the room's key.
        r.lock().relay_frame(&json!({ "t": "open", "c": 1 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 1, "d": json!({ "t": "who" }).to_string() }).to_string());
        let id = inner_msg(&frames(&mut rx)[0]);
        assert_eq!(id["t"], "id");
        let relay_pub = unb64(id["relay"].as_str().unwrap()).unwrap();
        assert_eq!(crypto::room_for(&relay_pub), r.lock().saved.room);
        let sig = p256::ecdsa::Signature::from_slice(&unb64(id["sig"].as_str().unwrap()).unwrap()).unwrap();
        let vk = p256::ecdsa::VerifyingKey::from_sec1_bytes(&relay_pub).unwrap();
        assert!(vk.verify(format!("{}{}", crypto::HOST_LABEL, id["host"].as_str().unwrap()).as_bytes(), &sig).is_ok());
        assert_eq!(id["host"], b64(&crypto::public_raw(&r.lock().host_secret().unwrap())));

        // Then the usual hello, marked "re": a new phone key, locked until checked.
        let phone = Phone { id: "phone-back01".into(), ..Phone::new() };
        let mut h: Value = serde_json::from_str(&phone.hello(None)).unwrap();
        h["re"] = json!(true);
        r.lock().relay_frame(&json!({ "t": "msg", "c": 1, "d": h.to_string() }).to_string());
        let f = frames(&mut rx);
        let host_pub = r.lock().host_secret().unwrap().public_key();
        let mut ch = crypto::Channel::phone(&phone.key, &host_pub, &phone.nonce, &unb64(inner_msg(&f[0])["n"].as_str().unwrap()).unwrap());
        let got = open_all(&mut ch, &f[1..]);
        assert_eq!(got[1]["need"], "reconnect");
        assert!(r.lock().saved.devices.len() == 1, "not saved before the check");
        assert!(r.send(Some(1), &json!({ "t": "app" })).is_err());
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 1, "op": "reconnect_pick", "device": old.id }));
        assert_eq!(open_all(&mut ch, &frames(&mut rx))[0]["ok"], false, "can't pick before the code");
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 2, "op": "unlock_code", "code": "000000" }));
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 3, "op": "unlock_code", "code": code_now(&r) }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!(got[1]["ok"], true, "{got:?}");
        assert_eq!(got[2]["need"], "which");
        assert_eq!(got[2]["phones"][0]["name"], "Vakhim's iPhone");
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 4, "op": "reconnect_pick", "device": old.id }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert_eq!(got[0]["ok"], true);
        assert_eq!((got[1]["t"].as_str(), got[1]["device"]["name"].as_str()), (Some("paired"), Some("Vakhim's iPhone")));
        assert_eq!(got[2]["t"], "unlocked");
        {
            let i = r.lock();
            assert_eq!(i.saved.devices.len(), 1, "it took the old phone's place");
            let d = &i.saved.devices[0];
            assert_eq!((d.id.as_str(), d.name.as_str(), d.added_at, d.push_kinds.clone()), ("phone-back01", "Vakhim's iPhone", 5, vec!["approval".to_string()]));
            assert!(i.provisional.is_empty());
        }
        assert!(r.send(Some(1), &json!({ "t": "app" })).is_ok());
        // The old key can't get in any more.
        let (_, f) = {
            r.lock().relay_frame(&json!({ "t": "open", "c": 2 }).to_string());
            r.lock().relay_frame(&json!({ "t": "msg", "c": 2, "d": old.hello(None) }).to_string());
            ((), frames(&mut rx))
        };
        let to_old: Vec<&Value> = f.iter().filter(|f| f["c"] == 2).collect();
        assert_eq!(inner_msg(to_old[0])["why"], "unknown", "{f:?}");
        assert_eq!(r.lock().alerts.len(), 1, "other phones are told");
        std::fs::remove_dir_all(r.lock().app_data.clone()).ok();
    }

    #[test]
    fn guessing_the_code_is_slowed_then_reconnecting_turns_off() {
        let (r, mut rx) = test_remote();
        let ch_of = |rx: &mut mpsc::UnboundedReceiver<String>, c: u64| {
            let phone = Phone { id: format!("phone-guess{c}"), ..Phone::new() };
            let mut h: Value = serde_json::from_str(&phone.hello(None)).unwrap();
            h["re"] = json!(true);
            connect_phone(&r, rx, c, &phone, h.to_string()).0
        };
        let mut ch = ch_of(&mut rx, 1);
        let wrong = |r: &Remote, ch: &mut crypto::Channel, c: u64, id: u64| send_req(r, ch, c, json!({ "t": "req", "id": id, "op": "unlock_code", "code": "000001" }));
        for n in 0..5 {
            wrong(&r, &mut ch, 1, n);
        }
        // Even the right code waits now (for every phone trying).
        send_req(&r, &mut ch, 1, json!({ "t": "req", "id": 9, "op": "unlock_code", "code": code_now(&r) }));
        let got = open_all(&mut ch, &frames(&mut rx));
        assert!(got[4]["error"].as_str().unwrap().contains("15 min"), "{got:?}");
        assert!(got[5]["error"].as_str().unwrap().contains("Try again in"));
        r.lock().re_wait = 0;
        let mut ch2 = ch_of(&mut rx, 2);
        for n in 0..5 {
            wrong(&r, &mut ch2, 2, n);
        }
        let f = frames(&mut rx);
        assert!(!r.lock().saved.reconnect && r.lock().saved.reconnect_off_at.is_some(), "10 wrong in a day: off");
        assert!(f.iter().any(|f| f["t"] == "kick" && f["c"] == 1) && f.iter().any(|f| f["t"] == "kick" && f["c"] == 2));
        // New tries are refused until it's turned back on.
        let phone = Phone::new();
        let mut h: Value = serde_json::from_str(&phone.hello(None)).unwrap();
        h["re"] = json!(true);
        r.lock().relay_frame(&json!({ "t": "open", "c": 3 }).to_string());
        r.lock().relay_frame(&json!({ "t": "msg", "c": 3, "d": h.to_string() }).to_string());
        assert_eq!(inner_msg(&frames(&mut rx)[0])["why"], "noreconnect");
        r.set_reconnect(true);
        assert!(r.view().reconnect && r.view().reconnect_off_at.is_none());
        std::fs::remove_dir_all(r.lock().app_data.clone()).ok();
    }

    #[test]
    fn wren_claims_its_name_and_picks_another_generated_one_if_taken() {
        let (r, mut rx) = test_remote();
        let first = r.lock().saved.name.clone();
        r.lock().relay_frame(&json!({ "t": "name", "ok": false, "why": "taken", "name": first }).to_string());
        let f = frames(&mut rx);
        let second = r.lock().saved.name.clone();
        assert_ne!(first, second);
        assert_eq!((f[0]["t"].as_str(), f[0]["name"].as_str()), (Some("name"), Some(second.as_str())));
        r.lock().relay_frame(&json!({ "t": "name", "ok": true, "name": second }).to_string());
        assert_eq!(r.view().name_state, "ok");
        // A name the person chose isn't replaced by itself.
        r.lock().saved.name_auto = false;
        r.lock().relay_frame(&json!({ "t": "name", "ok": false, "why": "taken", "name": second }).to_string());
        assert_eq!((r.view().name_state.as_str(), r.view().wren_name), ("taken", second));
        std::fs::remove_dir_all(r.lock().app_data.clone()).ok();
    }

    /// Real Wren side for checking the phone's lock screens in a browser (Face ID
    /// through a virtual authenticator, the authenticator code):
    /// `WREN_LOCK_E2E=<dir> WREN_RELAY_URL=http://localhost:PORT cargo test serve_phone_lock_for_a_while -- --nocapture`
    /// Writes <dir>/pair.txt (pairing link) and <dir>/totp.txt (the secret, base64url),
    /// allows every pairing, and answers with an empty app until <dir>/stop exists.
    #[test]
    fn serve_phone_lock_for_a_while() {
        let Ok(out) = std::env::var("WREN_LOCK_E2E") else { return };
        let out = std::path::PathBuf::from(out);
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let _guard = rt.enter();
        tauri::async_runtime::set(rt.handle().clone());
        let dir = std::env::temp_dir().join(format!("wren-remote-lock-{}", b64(&random::<6>())));
        let r = Remote::new(dir.clone(), None);
        let totp = twofa::new_totp_secret();
        // WREN_LOCK_MODE=reconnect: like a new Wren (no code yet, no Face ID lock): the phone sets the code up.
        if std::env::var("WREN_LOCK_MODE").as_deref() != Ok("reconnect") {
            let mut i = r.lock();
            i.saved.totp = Some(store::Totp { secret: b64(&totp), used: 0 });
            i.saved.passkey_lock = true;
        }
        std::fs::write(out.join("totp.txt"), b64(&totp)).unwrap();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel::<Value>();
        r.attach(Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(s) = body {
                let _ = ev_tx.send(serde_json::from_str(&s).unwrap());
            }
            Ok(())
        }));
        r.configure(true, false).unwrap();
        let start = std::time::Instant::now();
        let mut paired = false;
        while !out.join("stop").exists() && start.elapsed() < Duration::from_secs(300) {
            if !paired && r.view().status == "online" {
                std::fs::write(out.join("pair.txt"), r.pair().unwrap().url).unwrap();
                paired = true;
            }
            let Ok(ev) = ev_rx.recv_timeout(Duration::from_millis(200)) else { continue };
            println!("EVENT {}", ev["kind"]);
            if ev["kind"] == "reconnected" {
                std::fs::write(out.join("reconnected.txt"), ev.to_string()).ok();
            }
            if ev["kind"] == "status" {
                std::fs::write(out.join("view.json"), ev["view"].to_string()).ok();
            }
            match ev["kind"].as_str() {
                Some("pair_request") => {
                    r.confirm(ev["conn"].as_u64().unwrap(), !out.join("deny").exists()).unwrap();
                }
                Some("connected") => {
                    let app = json!({ "t": "app", "panes": [], "canAdd": true, "accounts": [], "installed": { "claude": true, "codex": false, "antigravity": false }, "folders": [], "defaultFolder": "/Users/me/Desktop", "history": [] });
                    r.send(ev["conn"].as_u64(), &app).unwrap();
                }
                Some("request") => {
                    let reply = json!({ "t": "res", "id": ev["msg"]["id"], "ok": true, "data": null });
                    let _ = r.send(ev["conn"].as_u64(), &reply);
                }
                Some("status") => println!("  {} {:?} locked={:?} passkey={:?}", ev["view"]["status"], ev["view"]["error"], ev["view"]["devices"].as_array().map(|d| d.iter().map(|x| x["locked"].clone()).collect::<Vec<_>>()), ev["view"]["devices"].as_array().map(|d| d.iter().map(|x| x["passkey"].clone()).collect::<Vec<_>>())),
                _ => {}
            }
        }
        r.stop();
        std::fs::remove_dir_all(&dir).ok();
    }
}
