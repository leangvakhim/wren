//! Conversation panes, each backed by one official CLI process: up to 4 on
//! screen, plus tasks that keep running after their pane was closed.

use std::collections::HashMap;
use std::ffi::OsString;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

use crate::events::UiEvent;
use crate::attachments::Outgoing;
use crate::link::{new_link, reply, reply_answers, reply_switched, Answers, Decision, Link};
use crate::providers::{codex_history_items, codex_thread_request, HistoryTurn, Parser, Permission, Provider, Skills};

/// 4 on screen + 8 in the background (SLOTS in +page.svelte).
pub const MAX_PANES: usize = 12;
const MAX_STDERR_LINES: usize = 200;

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PaneConfig {
    pub provider: Provider,
    /// The project folder the CLI works in.
    pub cwd: String,
    pub permission: Permission,
    /// Which account's login to use (None = the CLI's default login).
    #[serde(default)]
    pub account_id: Option<String>,
    /// Model id for the CLI (None/empty = the CLI's default).
    #[serde(default)]
    pub model: Option<String>,
    /// Effort tier (None/empty = the model's default).
    #[serde(default)]
    pub effort: Option<String>,
    /// The skills that are on (any mix) and the lean-memory rule.
    #[serde(default)]
    pub skills: Skills,
    /// GitHub account that gh and git use in this pane (None = the
    /// computer's normal setup).
    #[serde(default)]
    pub github_account_id: Option<String>,
    /// "Browser for the AI": the CLI gets a browser tool (Playwright MCP)
    /// for this session only.
    #[serde(default)]
    pub ai_browser: bool,
    /// Codex keeps the conversation in memory only: nothing goes into its
    /// own history (~/.codex, the Codex app). Wren's copy is the only one.
    #[serde(default)]
    pub codex_private: bool,
}

impl PaneConfig {
    fn private_codex(&self) -> bool {
        self.provider == Provider::Codex && self.codex_private
    }
}

struct Running {
    pid: Option<u32>,
    stdin_tx: Option<mpsc::UnboundedSender<String>>,
    kill_tx: Option<oneshot::Sender<()>>,
    alive: Arc<AtomicBool>,
    /// Frozen by Pause (the CLI and its commands get no CPU until Resume).
    paused: bool,
}

struct Session {
    cfg: PaneConfig,
    /// Account env (CLAUDE_CONFIG_DIR / CODEX_HOME), or why this account
    /// can't be used right now.
    env: Result<Vec<(String, String)>, String>,
    channel: Channel<UiEvent>,
    run: Option<Running>,
    /// The CLI's own session/conversation id, for resuming.
    provider_session: Arc<Mutex<Option<String>>>,
    /// Bumped on every restart so events from an old process are ignored.
    generation: Arc<AtomicU64>,
    /// Shared with the running process's parser: approvals waiting for the
    /// user, messages waiting for the CLI to be ready. New for each process.
    link: Link,
    /// Wren's attachments folder (Claude Code may read it).
    attach_dir: Option<String>,
    /// Where the AI's browser tool saves screenshots.
    browser_dir: Option<String>,
    /// Private Codex: the conversation so far, for the next process's new thread.
    /// After an edit (Codex): the chat before the edited message.
    history: Vec<HistoryTurn>,
    /// An earlier message was edited: where the next process cuts the saved
    /// conversation (see `UiEvent::Checkpoint`). Used once.
    rewind: Option<String>,
}

impl Session {
    fn is_running(&self) -> bool {
        self.run.as_ref().map(|r| r.alive.load(Ordering::SeqCst)).unwrap_or(false)
    }

    fn kill(&mut self) {
        if let Some(mut r) = self.run.take() {
            kill_tree(r.pid);
            if let Some(tx) = r.kill_tx.take() {
                let _ = tx.send(());
            }
        }
    }
}

#[derive(Default)]
pub struct Manager {
    sessions: Mutex<HashMap<String, Session>>,
    /// Wren's attachments folder: Claude Code gets read access to it (`--add-dir`).
    attach_dir: Mutex<Option<String>>,
    /// Output folder of the AI's browser tool.
    browser_dir: Mutex<Option<String>>,
}

impl Manager {
    pub fn set_attach_dir(&self, dir: String) {
        if let Ok(mut d) = self.attach_dir.lock() {
            *d = Some(dir);
        }
    }

    pub fn set_browser_dir(&self, dir: String) {
        if let Ok(mut d) = self.browser_dir.lock() {
            *d = Some(dir);
        }
    }

    pub fn open(
        &self,
        pane_id: String,
        cfg: PaneConfig,
        env: Result<Vec<(String, String)>, String>,
        channel: Channel<UiEvent>,
    ) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        if let Some(old) = map.get_mut(&pane_id) {
            old.kill();
        } else if map.len() >= MAX_PANES {
            return Err(format!("Wren supports at most {MAX_PANES} conversations at once."));
        }
        map.insert(
            pane_id,
            Session {
                cfg,
                env,
                channel,
                run: None,
                provider_session: Arc::new(Mutex::new(None)),
                generation: Arc::new(AtomicU64::new(0)),
                link: new_link(true),
                attach_dir: self.attach_dir.lock().ok().and_then(|d| d.clone()),
                browser_dir: self.browser_dir.lock().ok().and_then(|d| d.clone()),
                history: vec![],
                rewind: None,
            },
        );
        Ok(())
    }

    /// Change provider, folder or permission. This starts a fresh conversation.
    pub fn update(
        &self,
        pane_id: &str,
        cfg: PaneConfig,
        env: Result<Vec<(String, String)>, String>,
    ) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.generation.fetch_add(1, Ordering::SeqCst);
        *s.provider_session.lock().map_err(|e| e.to_string())? = None;
        s.cfg = cfg;
        s.env = env;
        Ok(())
    }

    /// For the tests below, which only run on Unix (they drive fake CLIs written as shell scripts).
    #[cfg(all(test, unix))]
    pub fn send(&self, pane_id: &str, text: String, files: Vec<Outgoing>) -> Result<(), String> {
        self.send_with_history(pane_id, text, files, vec![], None)
    }

    /// `history` = Wren's copy of the conversation before this message. Only
    /// used by a private Codex pane whose CLI has to start again (its new
    /// thread doesn't know the earlier turns), and by Codex after an edit if
    /// its thread can't be cut back. `codex_private` = the setting
    /// right now; it applies when the CLI (re)starts.
    pub fn send_with_history(
        &self,
        pane_id: &str,
        text: String,
        files: Vec<Outgoing>,
        history: Vec<HistoryTurn>,
        codex_private: Option<bool>,
    ) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        if s.cfg.cwd.is_empty() {
            return Err("Choose a project folder for this pane first.".into());
        }
        if let Err(e) = &s.env {
            return Err(e.clone());
        }
        let provider = s.cfg.provider;
        let text = match provider {
            // The first message a new process gets also carries the memory rule.
            Provider::Antigravity => s.cfg.skills.wrap_message(&text, !s.is_running()),
            _ => text,
        };
        if !s.is_running() {
            if let Some(p) = codex_private {
                s.cfg.codex_private = p;
            }
            s.history = history;
            spawn(s)?;
        }
        let tx = s.run.as_ref().and_then(|r| r.stdin_tx.as_ref()).ok_or("CLI is not accepting input")?;
        let mut link = s.link.lock().map_err(|e| e.to_string())?;
        if !link.ready {
            // Codex is still starting its thread; the parser sends it when ready.
            link.queued.push((text, files));
            return Ok(());
        }
        link.next_id += 1;
        let thread = s.provider_session.lock().map_err(|e| e.to_string())?.clone();
        let msg = provider.stdin_message(&text, &files, thread.as_deref(), link.next_id);
        tx.send(msg).map_err(|_| "CLI input is closed".to_string())?;
        Ok(())
    }

    /// The user answered an approval card.
    pub fn answer(&self, pane_id: &str, id: &str, decision: Decision) -> Result<(), String> {
        let map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get(pane_id).ok_or("unknown pane")?;
        let pending = s.link.lock().map_err(|e| e.to_string())?.pending.remove(id);
        let pending = pending.ok_or("This request is no longer waiting (the task was stopped or restarted).")?;
        let tx = s
            .run
            .as_ref()
            .filter(|_| s.is_running())
            .and_then(|r| r.stdin_tx.as_ref())
            .ok_or("This request is no longer waiting (the task was stopped).")?;
        tx.send(reply(&pending, decision)).map_err(|_| "CLI input is closed".to_string())
    }

    /// The user answered (or skipped, `None`) a question form.
    pub fn answer_question(&self, pane_id: &str, id: &str, answers: Answers) -> Result<(), String> {
        let map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get(pane_id).ok_or("unknown pane")?;
        let pending = s.link.lock().map_err(|e| e.to_string())?.pending.remove(id);
        let pending = pending.ok_or("These questions are no longer waiting (the task was stopped or restarted).")?;
        let line = reply_answers(&pending, &answers).ok_or("This isn't a question form.")?;
        let tx = s
            .run
            .as_ref()
            .filter(|_| s.is_running())
            .and_then(|r| r.stdin_tx.as_ref())
            .ok_or("These questions are no longer waiting (the task was stopped).")?;
        tx.send(line).map_err(|_| "CLI input is closed".to_string())
    }

    /// Change the permission WITHOUT losing the conversation (used by
    /// Antigravity's "Allow & retry" and the permission menu).
    pub fn set_permission(&self, pane_id: &str, permission: Permission) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.cfg.permission = permission;
        Ok(())
    }

    /// Change the permission WHILE a task runs, without stopping it. Claude
    /// Code switches at once (`set_permission_mode`); Codex answers its
    /// remaining requests by the new permission (the parser checks
    /// `LinkState::permission`); Antigravity can't change. Auto / Full also
    /// allow the approval cards that are waiting. Returns the ids of the cards
    /// allowed. The caller restarts the CLI after the task (`set_permission`)
    /// so the next message runs fully in the new mode.
    pub fn set_permission_live(&self, pane_id: &str, permission: Permission) -> Result<Vec<String>, String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.cfg.permission = permission;
        let provider = s.cfg.provider;
        let Some(tx) = s.run.as_ref().filter(|_| s.is_running()).and_then(|r| r.stdin_tx.clone()) else {
            return Ok(vec![]);
        };
        let mut link = s.link.lock().map_err(|e| e.to_string())?;
        link.permission = Some(permission);
        let mut allowed = vec![];
        if permission.never_asks() {
            let ids: Vec<String> = link.pending.iter().filter(|(_, p)| !p.is_question()).map(|(id, _)| id.clone()).collect();
            for id in ids {
                if let Some(p) = link.pending.remove(&id) {
                    tx.send(reply_switched(&p, permission.claude_mode())).map_err(|_| "CLI input is closed".to_string())?;
                    allowed.push(id);
                }
            }
        }
        if provider == Provider::Claude {
            link.next_id += 1;
            let req = serde_json::json!({"type": "control_request", "request_id": format!("wren-perm-{}", link.next_id),
                "request": {"subtype": "set_permission_mode", "mode": permission.claude_mode()}});
            tx.send(format!("{req}\n")).map_err(|_| "CLI input is closed".to_string())?;
        }
        Ok(allowed)
    }

    /// Change model/effort WITHOUT losing the conversation: the CLI is
    /// restarted on the next message and resumes the same session.
    pub fn set_model(&self, pane_id: &str, model: Option<String>, effort: Option<String>) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.cfg.model = model;
        s.cfg.effort = effort;
        Ok(())
    }

    /// Use another GitHub account WITHOUT losing the conversation (the CLI
    /// restarts with the new environment and resumes the same session).
    pub fn set_github(&self, pane_id: &str, github_account_id: Option<String>, env: Result<Vec<(String, String)>, String>) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.cfg.github_account_id = github_account_id;
        s.env = env;
        Ok(())
    }

    /// Turn skills (or the lean-memory rule) on or off WITHOUT losing the
    /// conversation (the CLI restarts with the new instructions and resumes
    /// the same session).
    pub fn set_skills(&self, pane_id: &str, skills: Skills) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        if s.cfg.skills == skills {
            return Ok(());
        }
        s.kill();
        s.cfg.skills = skills;
        Ok(())
    }

    /// Move the pane to another project folder WITHOUT losing the
    /// conversation: the CLI restarts there and resumes the same session
    /// (Claude finds a session saved under another folder by its id; Codex
    /// gets the new cwd in `thread/resume`).
    pub fn set_folder(&self, pane_id: &str, cwd: String) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.cfg.cwd = cwd;
        Ok(())
    }

    /// Turn "Browser for the AI" on or off WITHOUT losing the conversation.
    pub fn set_ai_browser(&self, pane_id: &str, on: bool) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.cfg.ai_browser = on;
        Ok(())
    }

    /// Open a saved conversation in this pane and continue it.
    pub fn resume(
        &self,
        pane_id: &str,
        cfg: PaneConfig,
        env: Result<Vec<(String, String)>, String>,
        session_id: Option<String>,
    ) -> Result<(), String> {
        self.update(pane_id, cfg, env)?;
        let map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get(pane_id).ok_or("unknown pane")?;
        *s.provider_session.lock().map_err(|e| e.to_string())? = session_id.filter(|x| !x.is_empty());
        Ok(())
    }

    /// The user edited an earlier message: stop the CLI and cut its saved
    /// conversation back so the edited message continues from there.
    /// Claude Code: `at` = the checkpoint of the turn BEFORE the edited
    /// message (`--resume-session-at`). Codex: `at` = the edited turn's
    /// checkpoint (`thread/revert`); private Codex only restarts (its next
    /// thread gets the `history` sent with the edited message). An error
    /// means it can't be done (the caller starts again with a recap).
    pub fn rewind(&self, pane_id: &str, at: String) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        let session = s.provider_session.lock().map_err(|e| e.to_string())?.clone().ok_or("This conversation has no saved copy in the AI yet.")?;
        match s.cfg.provider {
            Provider::Claude => {
                let dir = s.env.as_ref().ok().and_then(|e| e.iter().find(|(k, _)| k == "CLAUDE_CONFIG_DIR")).map(|(_, v)| v.into());
                let home = crate::handoff::cli_home(Provider::Claude, dir).ok_or("no Claude folder")?;
                if !crate::handoff::claude_has_entry(&home, &session, &at) {
                    return Err("Claude Code's saved conversation doesn't have that point any more.".into());
                }
            }
            // `thread/revert` when the thread opens. Private Codex keeps nothing:
            // its next thread gets Wren's copy of the chat before the edit.
            Provider::Codex => {}
            Provider::Antigravity => return Err("Antigravity can't go back in its conversation.".into()),
        }
        s.kill();
        // Lines from the stopped process must not end the next turn.
        s.generation.fetch_add(1, Ordering::SeqCst);
        s.rewind = (!s.cfg.private_codex()).then_some(at);
        Ok(())
    }

    /// `\new`: forget the conversation and start fresh (same CLI, folder, permission).
    pub fn new_conversation(&self, pane_id: &str) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        s.generation.fetch_add(1, Ordering::SeqCst);
        *s.provider_session.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }

    /// Stop the current work. The conversation can continue: the next
    /// message resumes it with the CLI's own session id.
    pub fn stop(&self, pane_id: &str) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        s.kill();
        Ok(())
    }

    /// Pause: freeze the CLI and everything it started, exactly where they
    /// are; Resume lets them go on. Returns false when nothing is running.
    pub fn pause(&self, pane_id: &str, paused: bool) -> Result<bool, String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        let s = map.get_mut(pane_id).ok_or("unknown pane")?;
        let running = s.is_running();
        let Some(r) = s.run.as_mut().filter(|_| running) else { return Ok(false) };
        if r.paused != paused {
            freeze_tree(r.pid, paused);
            r.paused = paused;
        }
        Ok(true)
    }

    pub fn close(&self, pane_id: &str) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|e| e.to_string())?;
        if let Some(mut s) = map.remove(pane_id) {
            s.generation.fetch_add(1, Ordering::SeqCst);
            s.kill();
        }
        Ok(())
    }

    /// Called when the app quits.
    pub fn kill_all(&self) {
        if let Ok(mut map) = self.sessions.lock() {
            for s in map.values_mut() {
                s.kill();
            }
            map.clear();
        }
    }
}

fn spawn(s: &mut Session) -> Result<(), String> {
    let provider = s.cfg.provider;
    let resume = s.provider_session.lock().map_err(|e| e.to_string())?.clone();
    let path_var = search_path();
    let bin = which::which_in(provider.binary(), Some(&path_var), &s.cfg.cwd).map_err(|_| {
        format!(
            "Could not find the `{}` CLI. Install it and sign in once in a terminal, then try again.",
            provider.binary()
        )
    })?;

    let mut cmd = Command::new(bin);
    cmd.args(provider.args(
        s.cfg.permission,
        resume.as_deref(),
        s.cfg.model.as_deref(),
        s.cfg.effort.as_deref(),
        &s.cfg.skills,
    ));
    let rewind = s.rewind.take().filter(|_| resume.is_some());
    if provider == Provider::Claude
        && let Some(at) = &rewind
    {
        // Continue from that point; the later part of the conversation is dropped.
        cmd.arg("--resume-session-at").arg(at);
    }
    if provider == Provider::Claude
        && let Some(d) = &s.attach_dir
    {
        // Attached files are read from Wren's private folder.
        cmd.arg("--add-dir").arg(d);
    }
    if s.cfg.ai_browser && provider != Provider::Antigravity {
        let npx = which::which_in("npx", Some(&path_var), &s.cfg.cwd).map_err(|_| {
            "\"Browser for the AI\" needs Node.js (it runs the browser tool with npx). Install Node.js from nodejs.org, or turn the browser off in the + menu.".to_string()
        })?;
        let out = s.browser_dir.clone().unwrap_or_else(|| std::env::temp_dir().join("wren-browser").to_string_lossy().to_string());
        cmd.args(provider.browser_args(&npx.to_string_lossy(), &out, s.cfg.permission));
    }
    cmd
        .current_dir(&s.cfg.cwd)
        .env("PATH", &path_var)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (k, v) in provider.env() {
        cmd.env(k, v);
    }
    for (k, v) in s.env.as_deref().unwrap_or_default() {
        cmd.env(k, v);
    }
    #[cfg(unix)]
    cmd.process_group(0); // so Stop also ends the commands the agent started
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let mut child = cmd.spawn().map_err(|e| format!("Could not start {}: {e}", provider.binary()))?;
    let pid = child.id();
    let alive = Arc::new(AtomicBool::new(true));
    let my_gen = s.generation.load(Ordering::SeqCst);
    let generation = s.generation.clone();
    let channel = s.channel.clone();

    // stdin writer
    let stdin_tx = child.stdin.take().map(|mut stdin| {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        tauri::async_runtime::spawn(async move {
            while let Some(line) = rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        });
        tx
    });

    // stdout reader -> parser -> UI (and answers back to the CLI)
    let stdout = child.stdout.take().ok_or("no stdout")?;
    // A fresh link per process: old approval requests can't be answered any more.
    s.link = new_link(!provider.needs_handshake());
    let private = s.cfg.private_codex();
    let history = std::mem::take(&mut s.history);
    if private {
        s.link.lock().map_err(|e| e.to_string())?.inject = Some(codex_history_items(&history));
    } else if provider == Provider::Codex
        && let Some(turn) = rewind
    {
        s.link.lock().map_err(|e| e.to_string())?.revert = Some((turn, codex_history_items(&history)));
    }
    let fallback = (provider == Provider::Codex && resume.is_some() && !private)
        .then(|| format!("{}\n", codex_thread_request("thread/start", s.cfg.permission, &s.cfg.cwd, None, false)));
    let mut parser = Parser::new(provider, s.provider_session.clone(), s.link.clone(), fallback).for_permission(s.cfg.permission);
    if let Some(tx) = &stdin_tx {
        for m in provider.startup_messages(s.cfg.permission, &s.cfg.cwd, resume.as_deref(), private) {
            let _ = tx.send(m);
        }
    }
    let (ch, g) = (channel.clone(), generation.clone());
    let reply_tx = stdin_tx.clone();
    let reader = tauri::async_runtime::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if g.load(Ordering::SeqCst) != my_gen {
                break;
            }
            for ev in parser.parse(&line) {
                let _ = ch.send(ev);
            }
            if let Some(tx) = &reply_tx {
                for r in parser.take_replies() {
                    let _ = tx.send(r);
                }
            }
        }
    });

    // stderr reader -> log lines
    if let Some(stderr) = child.stderr.take() {
        let (ch, g) = (channel.clone(), generation.clone());
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut n = 0;
            while let Ok(Some(line)) = lines.next_line().await {
                if g.load(Ordering::SeqCst) != my_gen || n >= MAX_STDERR_LINES {
                    continue;
                }
                n += 1;
                let _ = ch.send(UiEvent::Log { line });
            }
        });
    }

    // exit watcher
    let (kill_tx, kill_rx) = oneshot::channel::<()>();
    let alive2 = alive.clone();
    tauri::async_runtime::spawn(async move {
        let status = tokio::select! {
            st = child.wait() => st.ok(),
            _ = kill_rx => {
                let _ = child.kill().await;
                child.wait().await.ok()
            }
        };
        let _ = reader.await;
        alive2.store(false, Ordering::SeqCst);
        if generation.load(Ordering::SeqCst) == my_gen {
            let _ = channel.send(UiEvent::Exited { code: status.and_then(|s| s.code()) });
        }
    });

    s.run = Some(Running { pid, stdin_tx, kill_tx: Some(kill_tx), alive, paused: false });
    Ok(())
}

/// End the CLI and everything it started.
fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    #[cfg(unix)]
    unsafe {
        libc::killpg(pid as libc::pid_t, libc::SIGTERM);
        // A paused (stopped) process only receives the SIGTERM once it runs again.
        libc::killpg(pid as libc::pid_t, libc::SIGCONT);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .status();
    }
}

/// Pause / Resume the CLI and the commands it started. Unix: the whole
/// process group (like Ctrl+Z in a terminal). Windows: every process in the
/// tree is suspended / resumed.
fn freeze_tree(pid: Option<u32>, stop: bool) {
    let Some(pid) = pid else { return };
    #[cfg(unix)]
    unsafe {
        libc::killpg(pid as libc::pid_t, if stop { libc::SIGSTOP } else { libc::SIGCONT });
    }
    #[cfg(windows)]
    win_freeze::tree(pid, stop);
}

#[cfg(windows)]
mod win_freeze {
    use std::ffi::c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        pid: u32,
        heap_id: usize,
        module_id: u32,
        threads: u32,
        parent: u32,
        pri_class_base: i32,
        flags: u32,
        exe: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snap: *mut c_void, e: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snap: *mut c_void, e: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(h: *mut c_void) -> i32;
        fn NtResumeProcess(h: *mut c_void) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;

    pub fn tree(root: u32, stop: bool) {
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap as isize == -1 {
                return;
            }
            let mut e: ProcessEntry32W = std::mem::zeroed();
            e.size = std::mem::size_of::<ProcessEntry32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                pairs.push((e.pid, e.parent));
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
        // The CLI first (so it can't start new commands), then its children.
        let mut tree = vec![root];
        let mut i = 0;
        while i < tree.len() {
            let p = tree[i];
            for &(c, parent) in &pairs {
                if parent == p && c != p && !tree.contains(&c) {
                    tree.push(c);
                }
            }
            i += 1;
        }
        for pid in tree {
            unsafe {
                let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
                if h.is_null() {
                    continue;
                }
                if stop {
                    NtSuspendProcess(h);
                } else {
                    NtResumeProcess(h);
                }
                CloseHandle(h);
            }
        }
    }
}

/// Apps opened from the Dock/Finder don't get the PATH from your shell
/// profile, so CLIs installed with npm, Homebrew or their own installers
/// would not be found. Build a PATH from the login shell plus common
/// install locations. Computed once.
pub fn search_path() -> OsString {
    // The login-shell part is slow to compute, so it is cached; the app's own
    // PATH is read each time.
    static EXTRA: OnceLock<Vec<std::path::PathBuf>> = OnceLock::new();
    let extra = EXTRA.get_or_init(|| {
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        #[cfg(unix)]
        {
            if let Some(p) = login_shell_path() {
                dirs.extend(std::env::split_paths(&p));
            }
            if let Some(home) = std::env::var_os("HOME") {
                let home = std::path::PathBuf::from(home);
                for sub in [".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin", ".volta/bin", ".cargo/bin"] {
                    dirs.push(home.join(sub));
                }
            }
            for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
                dirs.push(d.into());
            }
        }
        #[cfg(windows)]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                dirs.push(std::path::PathBuf::from(appdata).join("npm"));
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                dirs.push(std::path::PathBuf::from(local).join("agy").join("bin"));
            }
            if let Some(profile) = std::env::var_os("USERPROFILE") {
                dirs.push(std::path::PathBuf::from(profile).join(".local").join("bin"));
            }
        }
        dirs
    });
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(extra.iter().cloned());
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    std::env::join_paths(dirs).unwrap_or_default()
}

#[cfg(unix)]
fn login_shell_path() -> Option<String> {
    use std::time::Duration;
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let out = std::process::Command::new(shell)
            .args(["-ilc", "printf '__WREN__%s__WREN__' \"$PATH\""])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let _ = tx.send(out);
    });
    let out = rx.recv_timeout(Duration::from_secs(4)).ok()?.ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let start = s.find("__WREN__")? + "__WREN__".len();
    let end = s[start..].find("__WREN__")? + start;
    Some(s[start..end].to_string())
}

/// Which CLIs are installed (provider -> full path).
pub fn detect_clis() -> HashMap<Provider, Option<String>> {
    let path = search_path();
    let cwd = std::env::temp_dir();
    [Provider::Claude, Provider::Codex, Provider::Antigravity]
        .into_iter()
        .map(|p| {
            let found = which::which_in(p.binary(), Some(&path), &cwd)
                .ok()
                .map(|b| b.to_string_lossy().to_string());
            (p, found)
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Process state letter from ps ("S" sleeping, "T" stopped), or None when gone.
    #[cfg(unix)]
    fn ps_state(pid: u32) -> Option<char> {
        let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().chars().next()
    }

    #[cfg(unix)]
    #[test]
    fn pause_freezes_the_cli_and_its_commands() {
        use std::os::unix::process::CommandExt;
        // A "CLI" that started a command of its own, like Claude running Bash.
        let mut cli = std::process::Command::new("/bin/sh")
            .args(["-c", "sleep 30 & echo $!; wait"])
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(cli.stdout.take().unwrap()), &mut line).unwrap();
        let child: u32 = line.trim().parse().unwrap();
        let pid = cli.id();
        let wait = |want: char, p: u32| (0..50).any(|_| ps_state(p) == Some(want) || { std::thread::sleep(std::time::Duration::from_millis(40)); false });

        freeze_tree(Some(pid), true);
        assert!(wait('T', pid), "the CLI is stopped");
        assert!(wait('T', child), "its command is stopped too");
        freeze_tree(Some(pid), false);
        assert!(wait('S', child), "the command runs again");

        // Stop while paused still ends everything.
        freeze_tree(Some(pid), true);
        assert!(wait('T', child));
        kill_tree(Some(pid));
        let status = cli.wait().unwrap();
        assert!(!status.success());
        assert!((0..50).any(|_| matches!(ps_state(child), None | Some('Z')) || { std::thread::sleep(std::time::Duration::from_millis(40)); false }), "the command ended");
    }
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    use tauri::ipc::InvokeResponseBody;

    fn script(dir: &std::path::Path, name: &str, body: &str) {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/bash\n{body}")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn wait_for(events: &Arc<Mutex<Vec<String>>>, needle: &str, n: usize) {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            if events.lock().unwrap().iter().filter(|e| e.contains(needle)).count() >= n {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {needle}: {:?}", events.lock().unwrap());
    }

    /// Collect a pane's events (test helper).
    fn collector() -> (Arc<Mutex<Vec<String>>>, Channel<UiEvent>) {
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        (events, channel)
    }

    #[test]
    /// Another folder keeps the conversation (the next start resumes the same
    /// session there); `update` (another AI) forgets it.
    fn set_folder_keeps_the_session() {
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: "/tmp/a".into(),
            permission: Permission::Manual,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let m = Manager::default();
        let (_events, ch) = collector();
        m.open("p".into(), cfg.clone(), Ok(vec![]), ch).unwrap();
        m.resume("p", cfg.clone(), Ok(vec![]), Some("s-1".into())).unwrap();
        m.set_folder("p", "/tmp/b".into()).unwrap();
        {
            let map = m.sessions.lock().unwrap();
            let s = map.get("p").unwrap();
            assert_eq!(s.cfg.cwd, "/tmp/b");
            assert_eq!(s.provider_session.lock().unwrap().as_deref(), Some("s-1"));
        }
        m.update("p", cfg, Ok(vec![])).unwrap();
        assert!(m.sessions.lock().unwrap().get("p").unwrap().provider_session.lock().unwrap().is_none());
    }

    #[test]
    /// The real Codex app-server against a fake OpenAI API whose model runs
    /// `touch` (WREN_FAKE_CODEX_HOME = a CODEX_HOME whose config.toml points
    /// at the fake server). Manual: Deny keeps the file away, Allow creates it.
    /// Auto: no card, the file is created.
    fn real_codex_approvals() {
        let Ok(home) = std::env::var("WREN_FAKE_CODEX_HOME") else { return };
        let dir = std::path::PathBuf::from("/tmp/proj");
        let file = dir.join("cx.txt");
        let env = vec![("CODEX_HOME".to_string(), home), ("FAKE_KEY".to_string(), "x".to_string())];
        let cfg = |perm| PaneConfig {
            provider: Provider::Codex,
            cwd: dir.to_string_lossy().to_string(),
            permission: perm,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let card_id = |events: &Arc<Mutex<Vec<String>>>, n: usize| {
            let e = events.lock().unwrap();
            let card = e.iter().filter(|s| s.contains("\"kind\":\"approval\"")).nth(n).unwrap().clone();
            assert!(card.contains("touch /tmp/proj/cx.txt"), "{card}");
            serde_json::from_str::<serde_json::Value>(&card).unwrap()["id"].as_str().unwrap().to_string()
        };
        let m = Manager::default();
        tauri::async_runtime::block_on(async {
            // Manual + Deny
            let _ = std::fs::remove_file(&file);
            let (events, ch) = collector();
            m.open("c1".into(), cfg(Permission::Manual), Ok(env.clone()), ch).unwrap();
            m.send("c1", "make a file".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 1);
            m.answer("c1", &card_id(&events, 0), Decision::Deny).unwrap();
            wait_for(&events, "turn_done", 1);
            assert!(!file.exists(), "denied: nothing ran");
            assert!(events.lock().unwrap().iter().any(|s| s.contains("\"kind\":\"tool_result\"") && s.contains("\"is_error\":true")));

            // Manual + Allow (same conversation, second turn)
            m.send("c1", "again".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 2);
            m.answer("c1", &card_id(&events, 1), Decision::Allow).unwrap();
            wait_for(&events, "turn_done", 2);
            assert!(file.exists(), "allowed: the command ran");
            {
                let e = events.lock().unwrap();
                let done: Vec<&String> = e.iter().filter(|s| s.contains("turn_done")).collect();
                assert!(done[1].contains("\"input_tokens\":160"), "per-turn usage: {}", done[1]);
            }

            // Auto: no card
            let _ = std::fs::remove_file(&file);
            let (events, ch) = collector();
            m.open("c2".into(), cfg(Permission::Auto), Ok(env.clone()), ch).unwrap();
            m.send("c2", "make a file".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 1);
            assert!(!events.lock().unwrap().iter().any(|s| s.contains("\"kind\":\"approval\"")));
            assert!(file.exists(), "auto: ran without asking");
        });
        m.kill_all();
    }

    #[test]
    /// Manual mode with the real Claude Code against a fake API that runs
    /// `touch` twice (WREN_FAKE_API2=<url>): the first request becomes a card,
    /// "Allow for this chat" lets the second run without asking.
    fn real_claude_manual_approval() {
        let Ok(api) = std::env::var("WREN_FAKE_API2") else { return };
        let dir = std::path::PathBuf::from("/tmp/proj");
        let _ = std::fs::remove_file(dir.join("a.txt"));
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        let m = Manager::default();
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Manual,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let cfgdir = std::env::temp_dir().join(format!("wren-manual-{}", std::process::id()));
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), cfgdir.to_string_lossy().to_string()),
        ];
        tauri::async_runtime::block_on(async {
            m.open("a1".into(), cfg, Ok(env), channel).unwrap();
            m.send("a1", "make a file".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 1);
            let id = {
                let e = events.lock().unwrap();
                let card = e.iter().find(|s| s.contains("\"kind\":\"approval\"")).unwrap().clone();
                assert!(card.contains("touch /tmp/proj/a.txt"), "{card}");
                serde_json::from_str::<serde_json::Value>(&card).unwrap()["id"].as_str().unwrap().to_string()
            };
            m.answer("a1", &id, Decision::AllowSession).unwrap();
            wait_for(&events, "turn_done", 1);
        });
        let e = events.lock().unwrap();
        assert_eq!(e.iter().filter(|s| s.contains("\"kind\":\"approval\"")).count(), 1, "asked once: {e:?}");
        assert!(dir.join("a.txt").exists(), "the allowed command ran");
        m.kill_all();
    }

    #[test]
    /// The real Claude Code against a fake API that runs two commands in one
    /// task (WREN_FAKE_API4=<url>, WREN_FAKE_DIR=<folder the commands touch>):
    /// the first asks in Manual; switching to Full access during the task
    /// allows it, and the second runs without asking.
    fn real_claude_live_permission() {
        let (Ok(api), Ok(dir)) = (std::env::var("WREN_FAKE_API4"), std::env::var("WREN_FAKE_DIR")) else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join("a.txt"));
        let _ = std::fs::remove_file(dir.join("b.txt"));
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        let m = Manager::default();
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Manual,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
        ];
        tauri::async_runtime::block_on(async {
            m.open("l1".into(), cfg, Ok(env), channel).unwrap();
            m.send("l1", "make two files".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 1);
            let id = {
                let e = events.lock().unwrap();
                let card = e.iter().find(|s| s.contains("\"kind\":\"approval\"")).unwrap().clone();
                serde_json::from_str::<serde_json::Value>(&card).unwrap()["id"].as_str().unwrap().to_string()
            };
            let allowed = m.set_permission_live("l1", Permission::Full).unwrap();
            assert_eq!(allowed, vec![id], "the waiting card is allowed by the switch");
            wait_for(&events, "turn_done", 1);
        });
        let e = events.lock().unwrap();
        assert_eq!(e.iter().filter(|s| s.contains("\"kind\":\"approval\"")).count(), 1, "the second command didn't ask: {e:?}");
        assert!(!e.iter().any(|s| s.contains("couldn't change the permission")), "{e:?}");
        assert!(dir.join("a.txt").exists() && dir.join("b.txt").exists(), "both commands ran: {e:?}");
        m.kill_all();
    }

    #[test]
    /// The real Claude Code against a fake API that calls AskUserQuestion
    /// (WREN_FAKE_API3=<url>): the form reaches Wren and the answers reach the model.
    fn real_claude_question_form() {
        let Ok(api) = std::env::var("WREN_FAKE_API3") else { return };
        // Every permission level shows the form (Auto / Full used to lose the tool).
        for (n, perm) in [Permission::Manual, Permission::Auto, Permission::Full].into_iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("wren-q-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let events = Arc::new(Mutex::new(Vec::<String>::new()));
            let ev2 = events.clone();
            let channel: Channel<UiEvent> = Channel::new(move |body| {
                if let InvokeResponseBody::Json(s) = body {
                    ev2.lock().unwrap().push(s);
                }
                Ok(())
            });
            let m = Manager::default();
            let cfg = PaneConfig {
                provider: Provider::Claude,
                cwd: dir.to_string_lossy().to_string(),
                permission: perm,
                account_id: None,
                model: None,
                effort: None,
                skills: Skills::default(),
                github_account_id: None,
                ai_browser: false,
            codex_private: false,
            };
            let env = vec![
                ("ANTHROPIC_BASE_URL".to_string(), api.clone()),
                ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
                ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
            ];
            tauri::async_runtime::block_on(async {
                m.open("q1".into(), cfg, Ok(env), channel).unwrap();
                m.send("q1", "ask me".into(), vec![]).unwrap();
                wait_for(&events, "\"kind\":\"question\"", 1);
                let id = {
                    let e = events.lock().unwrap();
                    let form = e.iter().find(|s| s.contains("\"kind\":\"question\"")).unwrap().clone();
                    assert!(form.contains("Which framework?"), "{perm:?}: {form}");
                    serde_json::from_str::<serde_json::Value>(&form).unwrap()["id"].as_str().unwrap().to_string()
                };
                let mut a = std::collections::HashMap::new();
                a.insert("Which framework?".to_string(), vec!["Svelte (Recommended)".to_string()]);
                m.answer_question("q1", &id, Some(a)).unwrap();
                wait_for(&events, "turn_done", 1);
            });
            let e = events.lock().unwrap().join("\n");
            assert!(e.contains("GOT: ") && e.contains("Svelte (Recommended)"), "{perm:?}: {e}");
            m.kill_all();
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    #[test]
    /// Switching account keeps the conversation: a turn with account A, the
    /// session copied to account B's folder, then B resumes it
    /// (WREN_FAKE_API3=<url>; the fake API logs what the model is sent to
    /// WREN_FAKE_LOG).
    fn real_claude_carry_session() {
        let (Ok(api), Ok(log)) = (std::env::var("WREN_FAKE_API3"), std::env::var("WREN_FAKE_LOG")) else { return };
        let dir = std::env::temp_dir().join(format!("wren-carry-{}", std::process::id()));
        let (home_a, home_b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&home_b).unwrap();
        let env = |home: &std::path::Path| {
            Ok(vec![
                ("ANTHROPIC_BASE_URL".to_string(), api.clone()),
                ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
                ("CLAUDE_CONFIG_DIR".to_string(), home.to_string_lossy().to_string()),
            ])
        };
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Manual,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let m = Manager::default();
        let (events, ch) = collector();
        tauri::async_runtime::block_on(async {
            m.open("k1".into(), cfg.clone(), env(&home_a), ch).unwrap();
            m.send("k1", "remember the word PELICAN".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 1);
        });
        let sid = {
            let e = events.lock().unwrap();
            let s = e.iter().find(|s| s.contains("session_started")).unwrap().clone();
            serde_json::from_str::<serde_json::Value>(&s).unwrap()["session_id"].as_str().unwrap().to_string()
        };
        assert!(crate::handoff::copy_session(Provider::Claude, &home_a, &home_b, &sid).unwrap());
        let _ = std::fs::remove_file(&log);
        tauri::async_runtime::block_on(async {
            m.resume("k1", cfg.clone(), env(&home_b), Some(sid.clone())).unwrap();
            m.send("k1", "which word?".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 2);
        });
        let sent = std::fs::read_to_string(&log).unwrap();
        assert!(
            sent.lines().any(|l| l.contains("PELICAN") && l.contains("which word?")),
            "account B's request carries the earlier turn: {sent}"
        );
        m.kill_all();
    }

    #[test]
    /// Same for Codex (WREN_FAKE_OPENAI=<base url ending in /v1>, WREN_FAKE_LOG):
    /// a thread started with account A continues with account B.
    fn real_codex_carry_session() {
        let (Ok(api), Ok(log)) = (std::env::var("WREN_FAKE_OPENAI"), std::env::var("WREN_FAKE_LOG")) else { return };
        let dir = std::env::temp_dir().join(format!("wren-cxcarry-{}", std::process::id()));
        let (home_a, home_b) = (dir.join("a"), dir.join("b"));
        let config = format!(
            "model = \"gpt-fake\"\nmodel_provider = \"fake\"\n[model_providers.fake]\nname = \"fake\"\nbase_url = \"{api}\"\nenv_key = \"FAKE_KEY\"\nwire_api = \"responses\"\n"
        );
        for h in [&home_a, &home_b] {
            std::fs::create_dir_all(h).unwrap();
            std::fs::write(h.join("config.toml"), &config).unwrap();
        }
        let env = |home: &std::path::Path| Ok(vec![("CODEX_HOME".to_string(), home.to_string_lossy().to_string()), ("FAKE_KEY".to_string(), "x".to_string())]);
        let cfg = PaneConfig {
            provider: Provider::Codex,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Auto,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let m = Manager::default();
        let (events, ch) = collector();
        tauri::async_runtime::block_on(async {
            m.open("x1".into(), cfg.clone(), env(&home_a), ch).unwrap();
            m.send("x1", "remember the word PELICAN".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 1);
        });
        let tid = {
            let e = events.lock().unwrap();
            let s = e.iter().find(|s| s.contains("session_started")).unwrap().clone();
            serde_json::from_str::<serde_json::Value>(&s).unwrap()["session_id"].as_str().unwrap().to_string()
        };
        m.stop("x1").unwrap();
        assert!(crate::handoff::copy_session(Provider::Codex, &home_a, &home_b, &tid).unwrap());
        let _ = std::fs::remove_file(&log);
        tauri::async_runtime::block_on(async {
            m.resume("x1", cfg.clone(), env(&home_b), Some(tid.clone())).unwrap();
            m.send("x1", "which word?".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 2);
        });
        let all = events.lock().unwrap().join("\n");
        assert!(!all.contains("couldn't reopen"), "resumed, not restarted: {all}");
        let sent = std::fs::read_to_string(&log).unwrap();
        assert!(
            sent.lines().any(|l| l.contains("PELICAN") && l.contains("which word?")),
            "account B's request carries the earlier turn: {sent}"
        );
        m.kill_all();
    }

    #[test]
    /// Private Codex with the real CLI (WREN_FAKE_OPENAI, WREN_FAKE_LOG): the
    /// conversation never reaches Codex's own files, and after a stop the new
    /// thread still knows the earlier turn (Wren's copy).
    fn real_codex_private() {
        let (Ok(api), Ok(log)) = (std::env::var("WREN_FAKE_OPENAI"), std::env::var("WREN_FAKE_LOG")) else { return };
        let dir = std::env::temp_dir().join(format!("wren-cxprivate-{}", std::process::id()));
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("config.toml"),
            format!("model = \"gpt-fake\"\nmodel_provider = \"fake\"\n[model_providers.fake]\nname = \"fake\"\nbase_url = \"{api}\"\nenv_key = \"FAKE_KEY\"\nwire_api = \"responses\"\n"),
        )
        .unwrap();
        let env = Ok(vec![("CODEX_HOME".to_string(), home.to_string_lossy().to_string()), ("FAKE_KEY".to_string(), "x".to_string())]);
        let cfg = PaneConfig {
            provider: Provider::Codex,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Auto,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: true,
        };
        let m = Manager::default();
        let (events, ch) = collector();
        let _ = std::fs::remove_file(&log);
        tauri::async_runtime::block_on(async {
            m.open("v1".into(), cfg, env, ch).unwrap();
            m.send("v1", "remember the word PELICAN".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 1);
            m.stop("v1").unwrap();
            wait_for(&events, "exited", 1);
            let history = vec![
                HistoryTurn { role: "user".into(), text: "remember the word PELICAN".into() },
                HistoryTurn { role: "assistant".into(), text: "ok".into() },
            ];
            m.send_with_history("v1", "which word?".into(), vec![], history, None).unwrap();
            wait_for(&events, "turn_done", 2);
        });
        m.kill_all();
        let all = events.lock().unwrap().join("\n");
        assert!(!all.contains("couldn't load"), "{all}");
        let sent = std::fs::read_to_string(&log).unwrap();
        let last = sent.lines().last().unwrap();
        assert!(last.contains("PELICAN") && last.contains("which word?"), "the new thread got the earlier turn: {sent}");
        // Nothing of the chat in Codex's own folder (history, state, logs).
        let mut found = vec![];
        fn walk(p: &std::path::Path, found: &mut Vec<String>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if std::fs::read(&path).map(|b| b.windows(7).any(|w| w == b"PELICAN")).unwrap_or(false) {
                    found.push(path.display().to_string());
                }
            }
        }
        walk(&home, &mut found);
        assert!(found.is_empty(), "chat text found in {found:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    /// The real Claude Code against a fake API (WREN_FAKE_API=<url>): a "hi" that
    /// makes Claude run a command (denied on its card) must still end its
    /// turn.
    fn real_claude_tool_turn_ends() {
        let Ok(api) = std::env::var("WREN_FAKE_API") else { return };
        let dir = std::env::temp_dir().join(format!("wren-real-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        let m = Manager::default();
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Manual,
            account_id: None,
            model: Some("opus".into()),
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
        ];
        tauri::async_runtime::block_on(async {
            m.open("r1".into(), cfg, Ok(env), channel).unwrap();
            m.send("r1", "hi".into(), vec![]).unwrap();
            // Manual: a command that needs approval becomes a card; Deny still ends the turn.
            wait_for(&events, "\"kind\":\"approval\"", 1);
            let card = events.lock().unwrap().iter().find(|s| s.contains("\"kind\":\"approval\"")).unwrap().clone();
            let id = serde_json::from_str::<serde_json::Value>(&card).unwrap()["id"].as_str().unwrap().to_string();
            m.answer("r1", &id, Decision::Deny).unwrap();
            wait_for(&events, "turn_done", 1);
        });
        let e = events.lock().unwrap();
        let kinds: Vec<&str> = e.iter().filter_map(|s| s.split("\"kind\":\"").nth(1)).map(|r| r.split('"').next().unwrap()).collect();
        assert!(kinds.contains(&"tool_use") && kinds.contains(&"tool_result"), "{kinds:?}");
        assert!(e.iter().any(|s| s.contains("Hi! Done.")), "{e:?}");
        m.kill_all();
    }

    /// The real Claude Code against a fake API (WREN_FAKE_API5=<url>) that answers
    /// "BG please" with a background `sleep 4` Bash call, then text, then
    /// "Background job finished: noticed." for the task notification. The pane
    /// must see the first turn end and Claude start again by itself.
    #[test]
    fn real_claude_background_followup() {
        let Ok(api) = std::env::var("WREN_FAKE_API5") else { return };
        let dir = std::env::temp_dir().join(format!("wren-real-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        let m = Manager::default();
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Full,
            account_id: None,
            model: Some("haiku".into()),
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
        ];
        tauri::async_runtime::block_on(async {
            m.open("bg".into(), cfg, Ok(env), channel).unwrap();
            m.send("bg", "BG please".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 2);
        });
        let e = events.lock().unwrap();
        let kinds: Vec<&str> = e.iter().filter_map(|s| s.split("\"kind\":\"").nth(1)).map(|r| r.split('"').next().unwrap()).collect();
        let order: Vec<&str> = kinds.iter().copied().filter(|k| matches!(*k, "turn_started" | "turn_done")).collect();
        assert_eq!(order, ["turn_started", "turn_done", "turn_started", "turn_done"], "{kinds:?}");
        let second = e.iter().position(|s| s.contains("turn_started")).unwrap();
        let later = e.iter().skip(second + 1).position(|s| s.contains("turn_started")).unwrap() + second + 1;
        assert!(e[later..].iter().any(|s| s.contains("Background job finished")), "{e:?}");
        m.kill_all();
    }

    /// The real Claude Code against a fake API (WREN_FAKE_API6=<url>) that answers
    /// "PAUSE please" with Bash `sleep 3 && echo slept > out.txt`. Pausing during
    /// the command freezes it (no file after 6 s); after Resume it finishes and
    /// the turn ends normally.
    #[test]
    fn real_claude_pause_freezes_its_command() {
        let Ok(api) = std::env::var("WREN_FAKE_API6") else { return };
        let dir = std::env::temp_dir().join(format!("wren-real-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (events, channel) = collector();
        let m = Manager::default();
        let cfg = PaneConfig {
            provider: Provider::Claude,
            cwd: dir.to_string_lossy().to_string(),
            permission: Permission::Full,
            account_id: None,
            model: Some("haiku".into()),
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
        ];
        let out = dir.join("out.txt");
        tauri::async_runtime::block_on(async {
            m.open("p".into(), cfg, Ok(env), channel).unwrap();
            m.send("p", "PAUSE please".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"tool_use\"", 1);
            std::thread::sleep(Duration::from_millis(300));
            assert!(m.pause("p", true).unwrap());
            std::thread::sleep(Duration::from_secs(6));
            assert!(!out.exists(), "the command ran while paused");
            assert!(!events.lock().unwrap().iter().any(|e| e.contains("turn_done")));
            assert!(m.pause("p", false).unwrap());
            wait_for(&events, "turn_done", 1);
        });
        assert_eq!(std::fs::read_to_string(&out).unwrap().trim(), "slept");
        let e = events.lock().unwrap();
        assert!(e.iter().any(|s| s.contains("Done after the pause.")), "{e:?}");
        assert!(!e.iter().any(|s| s.contains("\"error\":\"")), "{e:?}");
        m.kill_all();
    }

    #[test]
    fn fake_clis_end_to_end() {
        let dir = std::env::temp_dir().join(format!("wren-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Fake Claude Code: logs its args + privacy env, answers each stdin line.
        script(&dir, "claude", r#"
echo "ARGS $* PRIV=$CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC CFG=$CLAUDE_CONFIG_DIR" >&2
echo '{"type":"system","subtype":"init","session_id":"s1","model":"fake-model"}'
while read -r line; do
  echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"pong"}}}'
  echo '{"type":"assistant","message":{"content":[{"type":"text","text":"pong"}]}}'
  echo '{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.01,"usage":{"input_tokens":3,"output_tokens":1}}'
done
"#);
        // Fake Codex app-server: answers the thread request, asks to approve a
        // command on every turn, and finishes the turn once it gets an answer.
        script(&dir, "codex", r#"
echo "ARGS $*" >&2
while read -r line; do
  case "$line" in
    *'"thread/inject_items"'*) echo "INJECT $line" >&2; echo '{"id":"inject","result":{}}' ;;
    *'"thread/start"'*) echo "START $line" >&2; echo '{"id":"thread","result":{"thread":{"id":"t9"},"model":"fake"}}' ;;
    *'"thread/resume"'*) echo "RESUME $line" >&2; echo '{"id":"thread","result":{"thread":{"id":"t9"},"model":"fake"}}' ;;
    *'"turn/start"'*)
      echo "TURN $line" >&2
      echo '{"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":"touch x","status":"inProgress"}}}'
      echo '{"id":41,"method":"item/commandExecution/requestApproval","params":{"itemId":"c1","reason":"write a file"}}' ;;
    *'"decision"'*)
      echo "DECISION $line" >&2
      echo '{"method":"item/completed","params":{"item":{"type":"commandExecution","id":"c1","status":"completed","aggregatedOutput":"","exitCode":0}}}'
      echo '{"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m1","text":"ok"}}}'
      echo '{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"total":{"inputTokens":5,"cachedInputTokens":0,"outputTokens":2}}}}'
      echo '{"method":"turn/completed","params":{"turn":{"id":"u","status":"completed","error":null}}}' ;;
  esac
done
"#);
        let old = std::env::var("PATH").unwrap_or_default();
        // SAFETY: single test, set before any other thread reads PATH.
        unsafe { std::env::set_var("PATH", format!("{}:{old}", dir.display())) };

        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let channel: Channel<UiEvent> = Channel::new(move |body| {
            if let InvokeResponseBody::Json(s) = body {
                ev2.lock().unwrap().push(s);
            }
            Ok(())
        });
        let m = Manager::default();
        let cwd = dir.to_string_lossy().to_string();
        let cfg = |p| PaneConfig {
            provider: p,
            cwd: cwd.clone(),
            permission: Permission::Manual,
            account_id: None,
            model: None,
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        };

        tauri::async_runtime::block_on(async {
            // Claude: long-lived, multi-turn over stdin
            m.open("p1".into(), cfg(Provider::Claude), Ok(vec![("CLAUDE_CONFIG_DIR".into(), "/tmp/acct-1".into())]), channel.clone()).unwrap();
            m.send("p1", "ping".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 1);
            m.send("p1", "again".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 2);
            {
                let e = events.lock().unwrap();
                assert!(e.iter().any(|s| s.contains("--permission-mode default") && s.contains("PRIV=1") && s.contains("CFG=/tmp/acct-1")), "{e:?}");
                assert_eq!(e.iter().filter(|s| s.contains("ARGS")).count(), 1, "one process for two turns");
            }
            // Stop, then the next message resumes the CLI's session.
            m.stop("p1").unwrap();
            wait_for(&events, "exited", 1);
            m.send("p1", "after stop".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 3);
            assert!(events.lock().unwrap().iter().any(|s| s.contains("--resume s1")));
            // Changing the model keeps the conversation (resumes with the new model).
            m.set_model("p1", Some("opus".into()), Some("high".into())).unwrap();
            wait_for(&events, "exited", 2);
            m.send("p1", "with opus".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 4);
            assert!(events.lock().unwrap().iter().any(|s| s.contains("--resume s1 --model opus --effort high")));
            // Opening a saved conversation resumes its session id.
            m.resume("p1", cfg(Provider::Claude), Ok(vec![]), Some("saved-9".into())).unwrap();
            m.send("p1", "continue".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 5);
            assert!(events.lock().unwrap().iter().any(|s| s.contains("--resume saved-9")));

            // One pane more than the limit is refused.
            for i in 2..=MAX_PANES {
                m.open(format!("p{i}"), cfg(Provider::Claude), Ok(vec![]), channel.clone()).unwrap();
            }
            assert!(m.open("one-more".into(), cfg(Provider::Claude), Ok(vec![]), channel.clone()).is_err());
            // An account that can't be used (e.g. inactive Antigravity) refuses to send.
            m.update("p3", cfg(Provider::Claude), Err("not signed in".into())).unwrap();
            assert_eq!(m.send("p3", "x".into(), vec![]), Err("not signed in".to_string()));

            // Codex app-server: the first message waits for the thread, then the
            // approval card is answered and the turn finishes.
            events.lock().unwrap().clear();
            m.update("p2", cfg(Provider::Codex), Ok(vec![])).unwrap();
            m.send("p2", "hi".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 1);
            assert!(m.answer("p2", "codex-nope", Decision::Allow).is_err(), "unknown request");
            m.answer("p2", "codex-41", Decision::AllowSession).unwrap();
            wait_for(&events, "turn_done", 1);
            assert!(m.answer("p2", "codex-41", Decision::Allow).is_err(), "answered only once");
            {
                let e = events.lock().unwrap();
                assert!(e.iter().any(|s| s.contains("ARGS app-server")), "{e:?}");
                assert!(e.iter().any(|s| s.contains("TURN") && s.contains("\\\"threadId\\\":\\\"t9\\\"") && s.contains("hi")), "{e:?}");
                assert!(e.iter().any(|s| s.contains("DECISION") && s.contains("acceptForSession")), "{e:?}");
            }
            // After a stop, the next message resumes the same Codex thread.
            m.stop("p2").unwrap();
            wait_for(&events, "exited", 1);
            m.send("p2", "next".into(), vec![]).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 2);
            assert!(events.lock().unwrap().iter().any(|s| s.contains("RESUME") && s.contains("t9")));
            m.answer("p2", "codex-41", Decision::Deny).unwrap();
            wait_for(&events, "turn_done", 2);

            // Private Codex: a new in-memory thread every time, given Wren's copy
            // of the conversation before the waiting message.
            events.lock().unwrap().clear();
            m.update("p2", PaneConfig { codex_private: true, ..cfg(Provider::Codex) }, Ok(vec![])).unwrap();
            let history = vec![
                HistoryTurn { role: "user".into(), text: "remember PELICAN".into() },
                HistoryTurn { role: "assistant".into(), text: "noted".into() },
                HistoryTurn { role: "divider".into(), text: "skipped".into() },
            ];
            m.send_with_history("p2", "which word?".into(), vec![], history.clone(), None).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 1);
            {
                let e = events.lock().unwrap();
                let at = |k: &str| e.iter().position(|s| s.contains(k)).unwrap_or_else(|| panic!("{k}: {e:?}"));
                assert!(e[at("START")].contains("ephemeral"), "{e:?}");
                let inject = &e[at("INJECT")];
                assert!(inject.contains("PELICAN") && inject.contains("output_text") && !inject.contains("skipped"), "{inject}");
                assert!(at("INJECT") < at("TURN"), "history first, then the message: {e:?}");
            }
            // Stopped: no resume (nothing was saved), a new thread gets the history again.
            m.stop("p2").unwrap();
            wait_for(&events, "exited", 1);
            m.send_with_history("p2", "again".into(), vec![], history, None).unwrap();
            wait_for(&events, "\"kind\":\"approval\"", 2);
            {
                let e = events.lock().unwrap();
                assert!(!e.iter().any(|s| s.contains("RESUME")), "{e:?}");
                assert_eq!(e.iter().filter(|s| s.contains("INJECT")).count(), 2, "{e:?}");
            }
            m.kill_all();
        });
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The checkpoints a pane received so far (test helper).
    fn checkpoints(events: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| serde_json::from_str::<serde_json::Value>(e).ok())
            .filter(|v| v["kind"] == "checkpoint")
            .map(|v| v["at"].as_str().unwrap().to_string())
            .collect()
    }

    /// The answers of finished turns (fake APIs answer "SEEN: <user texts>").
    fn seen(events: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| serde_json::from_str::<serde_json::Value>(e).ok())
            .filter(|v| v["kind"] == "text_end")
            .filter_map(|v| v["full"].as_str().map(String::from))
            .filter(|t| t.starts_with("SEEN:"))
            .collect()
    }

    fn edit_cfg(provider: Provider, dir: &std::path::Path) -> PaneConfig {
        PaneConfig {
            provider,
            cwd: dir.join("proj").to_string_lossy().to_string(),
            permission: Permission::Full,
            account_id: None,
            model: (provider == Provider::Claude).then(|| "haiku".into()),
            effort: None,
            skills: Skills::default(),
            github_account_id: None,
            ai_browser: false,
            codex_private: false,
        }
    }

    #[test]
    /// Editing earlier messages with the real Claude Code against a fake API
    /// (WREN_FAKE_EDIT_CLAUDE=<url> answering "SEEN: <user texts>", and a Bash
    /// call for "TOOL"): each edit continues from the end of the turn before
    /// it (also after a tool call), and a later restart keeps following the
    /// edited branch.
    fn real_claude_edit_rewinds() {
        let Ok(api) = std::env::var("WREN_FAKE_EDIT_CLAUDE") else { return };
        let dir = std::env::temp_dir().join(format!("wren-real-edit-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let (events, channel) = collector();
        let m = Manager::default();
        let env = vec![
            ("ANTHROPIC_BASE_URL".to_string(), api),
            ("ANTHROPIC_API_KEY".to_string(), "sk-test".to_string()),
            ("CLAUDE_CONFIG_DIR".to_string(), dir.join("cfg").to_string_lossy().to_string()),
        ];
        tauri::async_runtime::block_on(async {
            m.open("p".into(), edit_cfg(Provider::Claude, &dir), Ok(env), channel).unwrap();
            // Turn 2 runs a Bash command (the fake API asks for one on "TOOL").
            for (i, t) in ["one", "two TOOL", "three"].iter().enumerate() {
                m.send("p", t.to_string(), vec![]).unwrap();
                wait_for(&events, "turn_done", i + 1);
            }
            let cps = checkpoints(&events);
            assert_eq!(cps.len(), 3, "{cps:?}");
            assert!(m.rewind("p", "not-a-point".into()).is_err(), "unknown points are refused before anything stops");
            // Edit "three": go back to the end of turn 2 (after its command).
            m.rewind("p", cps[1].clone()).unwrap();
            m.send("p", "three EDITED".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 4);
            // Edit "two TOOL": go back to the end of turn 1.
            m.rewind("p", cps[0].clone()).unwrap();
            m.send("p", "two EDITED".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 5);
            m.stop("p").unwrap();
            m.send("p", "four".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 6);
            m.kill_all();
        });
        assert_eq!(
            seen(&events),
            [
                "SEEN: one",
                "SEEN: one | two TOOL",
                "SEEN: one | two TOOL | three",
                "SEEN: one | two TOOL | three EDITED",
                "SEEN: one | two EDITED",
                "SEEN: one | two EDITED | four"
            ]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    /// Same with the real Codex (WREN_FAKE_EDIT_OPENAI=<base url ending in /v1>):
    /// `thread/revert` drops turn 2 and later, and the next restart keeps it so.
    fn real_codex_edit_reverts() {
        let Ok(api) = std::env::var("WREN_FAKE_EDIT_OPENAI") else { return };
        let dir = std::env::temp_dir().join(format!("wren-real-cxedit-{}", std::process::id()));
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        std::fs::write(
            home.join("config.toml"),
            format!("model = \"gpt-fake\"\nmodel_provider = \"fake\"\n[model_providers.fake]\nname = \"fake\"\nbase_url = \"{api}\"\nenv_key = \"FAKE_KEY\"\nwire_api = \"responses\"\n"),
        )
        .unwrap();
        let env = Ok(vec![("CODEX_HOME".to_string(), home.to_string_lossy().to_string()), ("FAKE_KEY".to_string(), "x".to_string())]);
        let (events, channel) = collector();
        let m = Manager::default();
        tauri::async_runtime::block_on(async {
            m.open("p".into(), edit_cfg(Provider::Codex, &dir), env, channel).unwrap();
            for (i, t) in ["one", "two", "three"].iter().enumerate() {
                m.send("p", t.to_string(), vec![]).unwrap();
                wait_for(&events, "turn_done", i + 1);
            }
            let cps = checkpoints(&events);
            assert_eq!(cps.len(), 3, "{cps:?}");
            // Edit "two": revert before turn 2.
            m.rewind("p", cps[1].clone()).unwrap();
            m.send_with_history("p", "two EDITED".into(), vec![], vec![HistoryTurn { role: "user".into(), text: "one".into() }], None).unwrap();
            wait_for(&events, "turn_done", 4);
            m.stop("p").unwrap();
            m.send("p", "four".into(), vec![]).unwrap();
            wait_for(&events, "turn_done", 5);
            m.kill_all();
        });
        assert_eq!(
            seen(&events),
            ["SEEN: one", "SEEN: one | two", "SEEN: one | two | three", "SEEN: one | two EDITED", "SEEN: one | two EDITED | four"]
        );
        assert!(!events.lock().unwrap().iter().any(|e| e.contains("couldn't go back")), "the revert worked");
        std::fs::remove_dir_all(&dir).ok();
    }
}
