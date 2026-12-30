//! SFTP destinations for published albums (Plan item 77 phase 2). Security
//! comes first (owner 2026-12-09):
//!
//! - **Servers** are set up once (`albums/sftp_servers.json`) and picked per
//!   album. They hold no secret.
//! - **Host keys** are checked against the user's `~/.ssh/known_hosts` and the
//!   app's own `albums/sftp_known_hosts`. A host the app has never seen is
//!   only trusted after the user compared its fingerprint; a host with any
//!   recorded key that does not match is refused, never offered for trust.
//! - **Algorithms**: modern only (russh built without CBC, SHA-1 or
//!   finite-field DH; the SHA-1 `ssh-rsa` signature is removed here too).
//! - **Sign-in**: SSH keys found as `ssh` finds them (ssh-agent, then the
//!   standard files in `~/.ssh`, read only while connecting), one chosen key
//!   file, or a password. A password or key
//!   passphrase is kept in the OS credential store only when the user ticks
//!   "Remember"; otherwise it is used for one connection and wiped.
//! - **Files** are written as `name.part` and renamed when complete; remote
//!   names are built from validated parts only.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use russh::Preferred;
use russh::client::{self, AuthResult};
use russh::keys::{
    self, Algorithm, HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate,
};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use tauri::{AppHandle, Manager};
use tokio::io::AsyncWriteExt;
use zeroize::Zeroizing;

use crate::blocking_command::run_blocking;
use crate::file_management::write_file_atomically;

const SERVERS_FILE: &str = "sftp_servers.json";
const KNOWN_HOSTS_FILE: &str = "sftp_known_hosts";
/// The files in the data folder's `albums` that belong to the app, not to the first library.
pub const SAVED_FILES: [&str; 2] = [SERVERS_FILE, KNOWN_HOSTS_FILE];
const SERVERS_VERSION: u32 = 1;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Keeps a connection alive while the photos render before the upload.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
const KEYRING_SERVICE: &str = "ThisIsRAW SFTP";
const PART_SUFFIX: &str = ".part";

/// A password or key passphrase: wiped from memory when dropped.
pub type Secret = Zeroizing<String>;

/// An SFTP server set up once and picked by published albums.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SftpServer {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub sign_in: SignIn,
    /// Whether a password or passphrase is in the OS credential store (the
    /// flag only: reading the store may ask the user).
    #[serde(default)]
    pub remembers_secret: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "method", rename_all = "camelCase")]
pub enum SignIn {
    /// As `ssh` signs in without options: the keys in ssh-agent (OpenSSH's
    /// agent pipe on Windows), then `~/.ssh/id_ed25519`, `id_ecdsa`, `id_rsa`.
    /// Servers saved by `1.153.0` as `agent` read as this.
    #[serde(alias = "agent")]
    SshKeys,
    /// A private key file; only its path is saved.
    #[serde(rename_all = "camelCase")]
    KeyFile {
        path: String,
    },
    Password,
}

impl SftpServer {
    /// What identifies the account: a remembered secret belongs to it.
    fn account(&self) -> (&str, u16, &str, &SignIn) {
        (&self.host, self.port, &self.user, &self.sign_in)
    }
}

#[derive(Serialize, Deserialize, Default)]
struct ServersFile {
    version: u32,
    #[serde(default)]
    servers: Vec<SftpServer>,
}

/// Why a connection did not get as far as an SFTP session. Sent to the UI,
/// which asks the user what to do; never carries a secret.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(
    tag = "sftp",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SftpProblem {
    /// Neither known_hosts file has a key for this host: show the
    /// fingerprint and trust `key` only if the user confirms.
    UnknownHost {
        server_id: String,
        host: String,
        fingerprint: String,
        key: String,
    },
    /// The host has recorded keys and offered another one.
    HostKeyChanged {
        host: String,
    },
    /// The offered key is marked `@revoked`.
    HostKeyRevoked {
        host: String,
    },
    /// A password or passphrase is needed and none is remembered.
    NeedsSecret {
        server_id: String,
    },
    /// The server refused the sign-in (or the passphrase did not open the
    /// key); `remembered` says the remembered secret was the one refused.
    SignInFailed {
        server_id: String,
        remembered: bool,
    },
    Failed {
        message: String,
    },
}

impl std::fmt::Display for SftpProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownHost { host, .. } => write!(f, "{host} is not a known host"),
            Self::HostKeyChanged { host } => write!(f, "The host key of {host} has changed"),
            Self::HostKeyRevoked { host } => write!(f, "The host key of {host} is revoked"),
            Self::NeedsSecret { .. } => write!(f, "A password or passphrase is needed"),
            Self::SignInFailed { .. } => write!(f, "The server refused the sign-in"),
            Self::Failed { message } => write!(f, "{message}"),
        }
    }
}

fn failed(message: impl Into<String>) -> SftpProblem {
    SftpProblem::Failed {
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------
// Servers
// ---------------------------------------------------------------------------

static SERVERS_LOCK: Mutex<()> = Mutex::new(());

/// The folder of the servers and the app's known hosts: `albums` in the data folder whichever
/// library is open, as every library uses the same servers.
fn sftp_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("albums");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn servers_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    Ok(sftp_dir(app_handle)?.join(SERVERS_FILE))
}

fn read_servers(path: &Path) -> Result<Vec<SftpServer>, String> {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let file: ServersFile = serde_json::from_str(&content)
                .map_err(|e| format!("Could not read the SFTP servers: {e}"))?;
            if file.version > SERVERS_VERSION {
                return Err("The SFTP servers were saved by a newer version of ThisIsRAW".into());
            }
            Ok(file.servers)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn write_servers(path: &Path, servers: Vec<SftpServer>) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = ServersFile {
        version: SERVERS_VERSION,
        servers,
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    write_file_atomically(path, json.as_bytes())
}

/// Adds the servers and known hosts in `backup`, the `albums` folder of a settings backup, to the
/// app's. A server in both is the backup's; the others stay, as another library's albums may
/// publish to them.
pub fn restore_from(app_handle: &AppHandle, backup: &Path) -> Result<(), String> {
    let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    merge_saved(backup, &sftp_dir(app_handle)?)
}

fn merge_saved(backup: &Path, saved: &Path) -> Result<(), String> {
    let mut servers = read_servers(&backup.join(SERVERS_FILE))?;
    if !servers.is_empty() {
        for server in read_servers(&saved.join(SERVERS_FILE))? {
            if servers.iter().all(|restored| restored.id != server.id) {
                servers.push(server);
            }
        }
        write_servers(&saved.join(SERVERS_FILE), servers)?;
    }

    let Ok(restored_hosts) = std::fs::read_to_string(backup.join(KNOWN_HOSTS_FILE)) else {
        return Ok(());
    };
    let known_hosts = saved.join(KNOWN_HOSTS_FILE);
    let mut hosts = std::fs::read_to_string(&known_hosts).unwrap_or_default();
    if !hosts.is_empty() && !hosts.ends_with('\n') {
        hosts.push('\n');
    }
    let missing: Vec<&str> = restored_hosts
        .lines()
        .filter(|line| hosts.lines().all(|known| known != *line))
        .collect();
    for line in missing {
        hosts.push_str(line);
        hosts.push('\n');
    }
    write_file_atomically(&known_hosts, hosts.as_bytes())
}

/// The server with this id.
pub fn find_server(app_handle: &AppHandle, server_id: &str) -> Result<SftpServer, String> {
    let path = servers_path(app_handle)?;
    let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_servers(&path)?
        .into_iter()
        .find(|server| server.id == server_id)
        .ok_or_else(|| "The album's SFTP server no longer exists".to_string())
}

fn set_remembers_secret(
    app_handle: &AppHandle,
    server_id: &str,
    remembers: bool,
) -> Result<(), String> {
    let path = servers_path(app_handle)?;
    let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut servers = read_servers(&path)?;
    let Some(server) = servers.iter_mut().find(|server| server.id == server_id) else {
        return Ok(());
    };
    if server.remembers_secret == remembers {
        return Ok(());
    }
    server.remembers_secret = remembers;
    write_servers(&path, servers)
}

/// A server as the user may save it: every part checked, so nothing odd
/// reaches the network code or the known_hosts files.
fn validate_server(server: &SftpServer) -> Result<(), String> {
    let is_plain = |text: &str| !text.is_empty() && !text.chars().any(char::is_control);
    let is_id = !server.id.is_empty()
        && server
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !is_id {
        return Err("Not a server id".into());
    }
    if !is_plain(server.name.trim()) {
        return Err("Give the server a name".into());
    }
    // A host name or IP address: no spaces, no known_hosts pattern characters.
    let is_host = is_plain(&server.host)
        && !server.host.starts_with('-')
        && !server.host.chars().any(|c| {
            c.is_whitespace()
                || matches!(c, ',' | '*' | '?' | '!' | '|' | '#' | '@' | '/' | '[' | ']')
        });
    if !is_host {
        return Err("Not a host name or address".into());
    }
    if server.port == 0 {
        return Err("Not a port".into());
    }
    if !is_plain(&server.user) || server.user.chars().any(char::is_whitespace) {
        return Err("Not a user name".into());
    }
    if let SignIn::KeyFile { path } = &server.sign_in
        && !Path::new(path).is_absolute()
    {
        return Err("Choose the key file".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn get_sftp_servers(app_handle: AppHandle) -> Result<Vec<SftpServer>, String> {
    run_blocking(move || {
        let path = servers_path(&app_handle)?;
        let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        read_servers(&path)
    })
    .await
}

/// Adds a server or changes one. A remembered secret is forgotten when the
/// account it belongs to changes.
#[tauri::command]
pub async fn save_sftp_server(server: SftpServer, app_handle: AppHandle) -> Result<(), String> {
    validate_server(&server)?;
    let forget = {
        let path = servers_path(&app_handle)?;
        let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut servers = read_servers(&path)?;
        let mut server = SftpServer {
            name: server.name.trim().to_string(),
            ..server
        };
        let forget = match servers.iter_mut().find(|known| known.id == server.id) {
            Some(known) => {
                let forget = known.remembers_secret && known.account() != server.account();
                server.remembers_secret = known.remembers_secret && !forget;
                *known = server.clone();
                forget.then(|| server.id.clone())
            }
            None => {
                server.remembers_secret = false;
                servers.push(server);
                None
            }
        };
        write_servers(&path, servers)?;
        forget
    };
    if let Some(server_id) = forget {
        forget_secret(server_id).await;
    }
    Ok(())
}

/// Removes a server and its remembered secret. `in_use` albums publish to it:
/// the caller refuses first (`album_publish::remove_sftp_server`).
pub async fn remove_server(app_handle: &AppHandle, server_id: &str) -> Result<(), String> {
    {
        let path = servers_path(app_handle)?;
        let _guard = SERVERS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut servers = read_servers(&path)?;
        servers.retain(|server| server.id != server_id);
        write_servers(&path, servers)?;
    }
    forget_secret(server_id.to_string()).await;
    Ok(())
}

/// Forgets a server's remembered password or passphrase.
#[tauri::command]
pub async fn forget_sftp_secret(server_id: String, app_handle: AppHandle) -> Result<(), String> {
    forget_secret(server_id.clone()).await;
    set_remembers_secret(&app_handle, &server_id, false)
}

// ---------------------------------------------------------------------------
// Remembered secrets (OS credential store, opt-in)
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn credential_store() -> Option<Arc<keyring_core::CredentialStore>> {
    use std::sync::OnceLock;
    static STORE: OnceLock<Option<Arc<keyring_core::CredentialStore>>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            #[cfg(target_os = "macos")]
            let store = apple_native_keyring_store::keychain::Store::new()
                .map(|store| store as Arc<keyring_core::CredentialStore>);
            #[cfg(target_os = "windows")]
            let store = windows_native_keyring_store::Store::new()
                .map(|store| store as Arc<keyring_core::CredentialStore>);
            #[cfg(target_os = "linux")]
            let store = zbus_secret_service_keyring_store::Store::new()
                .map(|store| store as Arc<keyring_core::CredentialStore>);
            store
                .inspect_err(|e| log::warn!("No credential store for SFTP passwords: {e}"))
                .ok()
        })
        .clone()
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn credential_store() -> Option<Arc<keyring_core::CredentialStore>> {
    None
}

fn secret_entry(server_id: &str) -> Option<keyring_core::Entry> {
    credential_store()?
        .build(KEYRING_SERVICE, server_id, None)
        .inspect_err(|e| log::warn!("Could not open a credential store entry: {e}"))
        .ok()
}

// Store calls may block (and ask the user), so they run off the async threads.

async fn remembered_secret(server_id: String) -> Option<Secret> {
    run_blocking(move || {
        let Some(entry) = secret_entry(&server_id) else {
            return Ok(None);
        };
        match entry.get_password() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("Could not read a remembered SFTP secret: {e}")),
        }
    })
    .await
    .inspect_err(|e| log::warn!("{e}"))
    .ok()
    .flatten()
}

async fn remember_secret(server_id: String, secret: Secret) -> bool {
    run_blocking(move || {
        let entry = secret_entry(&server_id).ok_or("No credential store")?;
        entry
            .set_password(&secret)
            .map_err(|e| format!("Could not remember an SFTP secret: {e}"))
    })
    .await
    .inspect_err(|e| log::warn!("{e}"))
    .is_ok()
}

async fn forget_secret(server_id: String) {
    let forgotten = run_blocking(move || {
        match secret_entry(&server_id).map(|entry| entry.delete_credential()) {
            None | Some(Ok(())) | Some(Err(keyring_core::Error::NoEntry)) => Ok(()),
            Some(Err(e)) => Err(format!("Could not forget an SFTP secret: {e}")),
        }
    })
    .await;
    if let Err(e) = forgotten {
        log::warn!("{e}");
    }
}

/// Whether this computer can remember secrets at all (no keyring in some
/// Linux sessions): the UI hides "Remember" when it cannot.
#[tauri::command]
pub async fn can_remember_sftp_secrets() -> Result<bool, String> {
    run_blocking(|| Ok(credential_store().is_some())).await
}

// ---------------------------------------------------------------------------
// Host keys
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostVerdict {
    Trusted,
    Unknown,
    Changed,
    Revoked,
}

/// One known_hosts line that names the host (or revokes a key anywhere).
struct HostLine<'a> {
    revoked: bool,
    key_type: &'a str,
    key: &'a str,
}

/// `host` as known_hosts writes it: bare on port 22, `[host]:port` otherwise.
fn host_pattern(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    if port == 22 {
        host
    } else {
        format!("[{host}]:{port}")
    }
}

/// `*` and `?` wildcards, as OpenSSH matches host patterns.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t, mut star, mut mark) = (0, 0, None, 0);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star) = star {
            p = star + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// A hashed name `|1|salt|hash`: HMAC-SHA1 of the name keyed by the salt.
fn hashed_name_matches(entry: &str, name: &str) -> bool {
    use base64::Engine;
    let mut parts = entry.split('|').skip(2);
    let (Some(salt), Some(hash)) = (parts.next(), parts.next()) else {
        return false;
    };
    let engine = base64::engine::general_purpose::STANDARD;
    let (Ok(salt), Ok(hash)) = (engine.decode(salt), engine.decode(hash)) else {
        return false;
    };
    let Ok(mac) = Hmac::<Sha1>::new_from_slice(&salt) else {
        return false;
    };
    mac.chain_update(name.as_bytes())
        .verify_slice(&hash)
        .is_ok()
}

/// Whether a comma-separated host list names `name`: a negated pattern that
/// matches excludes the line, as in OpenSSH.
fn hosts_match(hosts: &str, name: &str) -> bool {
    let mut matched = false;
    for entry in hosts.split(',') {
        let entry_lower = entry.to_ascii_lowercase();
        if let Some(negated) = entry_lower.strip_prefix('!') {
            if wildcard_match(negated, name) {
                return false;
            }
        } else if entry.starts_with("|1|") {
            matched |= hashed_name_matches(entry, name);
        } else {
            matched |= wildcard_match(&entry_lower, name);
        }
    }
    matched
}

fn host_lines<'a>(content: &'a str, name: &'a str) -> impl Iterator<Item = HostLine<'a>> + 'a {
    content.lines().filter_map(move |line| {
        let mut fields = line.split_whitespace();
        let first = fields.next()?;
        if first.starts_with('#') {
            return None;
        }
        let (marker, hosts) = match first.strip_prefix('@') {
            Some(marker) => (Some(marker), fields.next()?),
            None => (None, first),
        };
        let (key_type, key) = (fields.next()?, fields.next()?);
        match marker {
            // A revoked key is refused whichever host offers it.
            Some("revoked") => Some(HostLine {
                revoked: true,
                key_type,
                key,
            }),
            // Certificates are never asked for (no certificate algorithms).
            Some(_) => None,
            None => hosts_match(hosts, name).then_some(HostLine {
                revoked: false,
                key_type,
                key,
            }),
        }
    })
}

fn same_key(line: &HostLine, offered: &PublicKey) -> bool {
    keys::parse_public_key_base64(line.key)
        .is_ok_and(|recorded| recorded.key_data() == offered.key_data())
}

/// Checks the offered key against every known_hosts text: revoked anywhere
/// → Revoked; recorded and equal → Trusted; any other key recorded for the
/// host (of any type, or unreadable) → Changed; nothing recorded → Unknown.
fn host_verdict(files: &[String], host: &str, port: u16, offered: &PublicKey) -> HostVerdict {
    let name = host_pattern(host, port);
    let (mut trusted, mut recorded) = (false, false);
    for content in files {
        for line in host_lines(content, &name) {
            if line.revoked {
                if same_key(&line, offered) {
                    return HostVerdict::Revoked;
                }
                continue;
            }
            recorded = true;
            trusted |= same_key(&line, offered);
        }
    }
    match (trusted, recorded) {
        (true, _) => HostVerdict::Trusted,
        (false, true) => HostVerdict::Changed,
        (false, false) => HostVerdict::Unknown,
    }
}

/// The key types recorded for the host, so a known server is asked for the
/// key already on record instead of one it would have to prove anew.
fn recorded_key_types(files: &[String], host: &str, port: u16) -> Vec<String> {
    let name = host_pattern(host, port);
    files
        .iter()
        .flat_map(|content| {
            host_lines(content, &name)
                .filter(|line| !line.revoked)
                .map(|line| line.key_type.to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The user's OpenSSH folder (`~/.ssh`, `%USERPROFILE%\.ssh` on Windows).
fn user_ssh_dir() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join(".ssh"))
}

fn known_hosts_paths(app_handle: &AppHandle) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    if let Some(ssh_dir) = user_ssh_dir() {
        paths.push(ssh_dir.join("known_hosts"));
    }
    paths.push(sftp_dir(app_handle)?.join(KNOWN_HOSTS_FILE));
    Ok(paths)
}

/// Every known_hosts file's text (a missing file reads as empty).
fn read_known_hosts(paths: &[PathBuf]) -> Result<Vec<String>, String> {
    paths
        .iter()
        .map(|path| match std::fs::read_to_string(path) {
            Ok(content) => Ok(content),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("Could not read {}: {e}", path.display())),
        })
        .collect()
}

/// Host key algorithms, modern only: russh's list without the SHA-1
/// `ssh-rsa` signature, with the types recorded for the host first.
fn preferred_algorithms(recorded_types: &[String]) -> Preferred {
    let mut keys: Vec<Algorithm> = Preferred::DEFAULT
        .key
        .iter()
        .filter(|algorithm| !matches!(algorithm, Algorithm::Rsa { hash: None }))
        .cloned()
        .collect();
    let is_recorded = |algorithm: &Algorithm| {
        recorded_types.iter().any(|recorded| match algorithm {
            Algorithm::Rsa { .. } => recorded == "ssh-rsa",
            other => *recorded == other.as_str(),
        })
    };
    keys.sort_by_key(|algorithm| !is_recorded(algorithm));
    Preferred {
        key: Cow::Owned(keys),
        ..Preferred::DEFAULT
    }
}

/// Trusts a server's host key after the user compared its fingerprint: the
/// key is added to the app's own known_hosts, never the user's. Refused if
/// the host already has a recorded key (a changed key is never accepted).
#[tauri::command]
pub async fn trust_sftp_host(
    server_id: String,
    key: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    run_blocking(move || trust_host(&app_handle, &server_id, &key)).await
}

fn trust_host(app_handle: &AppHandle, server_id: &str, key: &str) -> Result<(), String> {
    let server = find_server(app_handle, server_id)?;
    let offered = PublicKey::from_openssh(key).map_err(|e| format!("Not a host key: {e}"))?;
    let paths = known_hosts_paths(app_handle)?;
    match host_verdict(
        &read_known_hosts(&paths)?,
        &server.host,
        server.port,
        &offered,
    ) {
        HostVerdict::Trusted => return Ok(()),
        HostVerdict::Unknown => {}
        HostVerdict::Changed | HostVerdict::Revoked => {
            return Err(format!("The host key of {} cannot be trusted", server.host));
        }
    }
    let own = paths.last().ok_or("No known_hosts file")?;
    let line = format!(
        "{} {}\n",
        host_pattern(&server.host, server.port),
        offered.to_openssh().map_err(|e| e.to_string())?
    );
    let _guard = KNOWN_HOSTS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut content = std::fs::read_to_string(own).unwrap_or_default();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&line);
    write_file_atomically(own, content.as_bytes())
}

/// Guards the app's own known_hosts file between trusting and forgetting.
static KNOWN_HOSTS_LOCK: Mutex<()> = Mutex::new(());

/// What Forget Host Key did.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgottenHost {
    /// Keys removed from ThisIsRAW's own known_hosts.
    removed: usize,
    /// The user's `~/.ssh/known_hosts` also has the host; it is left alone.
    in_user_known_hosts: bool,
}

/// `content` without the plain lines that name `name` (marker lines and
/// comments stay), and how many were dropped.
fn without_host(content: &str, name: &str) -> (String, usize) {
    let mut removed = 0;
    let mut kept = String::new();
    for line in content.lines() {
        let first = line.split_whitespace().next().unwrap_or("");
        let names_host = !first.starts_with(['#', '@']) && hosts_match(first, name);
        if names_host {
            removed += 1;
        } else {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    (kept, removed)
}

/// Forgets the host keys ThisIsRAW recorded for a server (after the user
/// confirmed a legitimate change), so the next connection shows the new
/// fingerprint to compare. The user's own known_hosts is never edited.
#[tauri::command]
pub async fn forget_sftp_host(
    server_id: String,
    app_handle: AppHandle,
) -> Result<ForgottenHost, String> {
    run_blocking(move || {
        let server = find_server(&app_handle, &server_id)?;
        let name = host_pattern(&server.host, server.port);
        let paths = known_hosts_paths(&app_handle)?;
        let own = paths.last().ok_or("No known_hosts file")?;
        let _guard = KNOWN_HOSTS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let content = read_known_hosts(std::slice::from_ref(own))?.concat();
        let (kept, removed) = without_host(&content, &name);
        if removed > 0 {
            write_file_atomically(own, kept.as_bytes())?;
        }
        let in_user_known_hosts = paths.len() > 1
            && read_known_hosts(&paths[..1])?
                .iter()
                .any(|content| host_lines(content, &name).any(|line| !line.revoked));
        Ok(ForgottenHost {
            removed,
            in_user_known_hosts,
        })
    })
    .await
}

/// Checks the server's key before any secret is sent (russh calls this right
/// after the key exchange) and keeps the verdict for the error report.
struct HostKeyGuard {
    host: String,
    port: u16,
    known_hosts: Vec<String>,
    refused: Arc<Mutex<Option<(HostVerdict, PublicKey)>>>,
}

impl client::Handler for HostKeyGuard {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server_key else {
            // Only plain host keys are asked for.
            return Ok(false);
        };
        let verdict = host_verdict(&self.known_hosts, &self.host, self.port, key);
        if verdict == HostVerdict::Trusted {
            return Ok(true);
        }
        *self.refused.lock().unwrap_or_else(|e| e.into_inner()) = Some((verdict, key.clone()));
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// Connecting and signing in
// ---------------------------------------------------------------------------

/// An open SFTP session on one album's remote folder.
pub struct SftpConnection {
    handle: client::Handle<HostKeyGuard>,
    sftp: SftpSession,
    folder: String,
    /// Folders known to exist, so each is created at most once.
    made_folders: HashSet<String>,
}

/// The remote folder as given, checked: `/`-separated, no `.` or `..` parts,
/// no backslashes or control characters. Empty means the account's home.
pub fn remote_folder(folder: &str) -> Result<String, String> {
    let trimmed = folder.trim();
    let is_absolute = trimmed.starts_with('/');
    let parts: Vec<&str> = trimmed.split('/').filter(|part| !part.is_empty()).collect();
    let is_safe = parts.iter().all(|part| {
        *part != "." && *part != ".." && !part.contains('\\') && !part.chars().any(char::is_control)
    });
    if !is_safe {
        return Err("Not a remote folder".into());
    }
    let joined = parts.join("/");
    Ok(if is_absolute {
        format!("/{joined}")
    } else {
        joined
    })
}

/// A published file's remote path: its own parts checked the same way, and
/// never absolute, so a file stays inside the album's folder.
fn remote_path(folder: &str, file: &str) -> Result<String, String> {
    let parts: Vec<&str> = file.split('/').collect();
    let is_safe = !file.is_empty()
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && !part.contains('\\')
                && !part.chars().any(char::is_control)
        });
    if !is_safe {
        return Err(format!("Not a file name to publish: {file}"));
    }
    Ok(match folder {
        "" => file.to_string(),
        "/" => format!("/{file}"),
        folder => format!("{folder}/{file}"),
    })
}

fn connection_error(error: impl std::fmt::Display) -> SftpProblem {
    failed(format!("Could not connect: {error}"))
}

/// The RSA signature to sign in with: SHA-2 only, as the server announces
/// (`None` for other keys; `Err` when the server knows only SHA-1).
async fn rsa_hash(
    handle: &client::Handle<HostKeyGuard>,
    key_is_rsa: bool,
) -> Result<Option<HashAlg>, SftpProblem> {
    if !key_is_rsa {
        return Ok(None);
    }
    match handle.best_supported_rsa_hash().await {
        Ok(Some(Some(hash))) => Ok(Some(hash)),
        Ok(_) => Err(failed(
            "The server accepts RSA keys only with SHA-1, which is not allowed",
        )),
        Err(e) => Err(connection_error(e)),
    }
}

/// The standard key files `ssh` tries in `~/.ssh` (modern types first).
const DEFAULT_KEY_FILES: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

#[cfg(unix)]
async fn connect_agent() -> Result<
    keys::agent::client::AgentClient<
        impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
    >,
    keys::Error,
> {
    keys::agent::client::AgentClient::connect_env().await
}

#[cfg(windows)]
async fn connect_agent() -> Result<
    keys::agent::client::AgentClient<
        impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
    >,
    keys::Error,
> {
    keys::agent::client::AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await
}

/// Signs in with each key ssh-agent holds (RSA keys only with SHA-2) and
/// notes every key offered, so the same key is not offered again from a file.
async fn sign_in_with_agent<S>(
    handle: &mut client::Handle<HostKeyGuard>,
    user: &str,
    mut agent: keys::agent::client::AgentClient<S>,
    offered: &mut Vec<PublicKey>,
) -> Result<bool, SftpProblem>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let identities = agent
        .request_identities()
        .await
        .map_err(|e| failed(format!("ssh-agent did not answer: {e}")))?;
    for identity in identities {
        let keys::agent::AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        let Ok(hash) = rsa_hash(handle, key.algorithm().is_rsa()).await else {
            continue;
        };
        offered.push(key.clone());
        match handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
        {
            Ok(AuthResult::Success) => return Ok(true),
            Ok(_) => {}
            Err(e) => log::info!("ssh-agent could not sign with a key: {e}"),
        }
    }
    Ok(false)
}

/// Signs in with one private key; `Ok(false)`: the server refused it.
async fn sign_in_with_key(
    handle: &mut client::Handle<HostKeyGuard>,
    user: &str,
    key: keys::PrivateKey,
    hash: Option<HashAlg>,
) -> Result<bool, SftpProblem> {
    let result = handle
        .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
        .await
        .map_err(connection_error)?;
    Ok(result.success())
}

/// A private key file opened with `passphrase` if it is locked.
enum KeyFile {
    Open(keys::PrivateKey),
    /// Locked, and opened with the passphrase.
    Unlocked(keys::PrivateKey),
    /// Locked, and no passphrase was given.
    Locked,
    /// Locked, and the passphrase did not open it.
    WrongPassphrase,
    Unreadable(String),
}

fn open_key_file(text: &str, passphrase: Option<&Secret>) -> KeyFile {
    match keys::decode_secret_key(text, None) {
        Ok(key) => KeyFile::Open(key),
        Err(keys::Error::KeyIsEncrypted) => match passphrase {
            None => KeyFile::Locked,
            Some(passphrase) => match keys::decode_secret_key(text, Some(passphrase)) {
                Ok(key) => KeyFile::Unlocked(key),
                Err(_) => KeyFile::WrongPassphrase,
            },
        },
        Err(e) => KeyFile::Unreadable(e.to_string()),
    }
}

/// Signs in the way `ssh` does without options: the keys in ssh-agent, then
/// the standard key files in `ssh_dir`. Locked keys are opened with `secret`,
/// or asked for once the others were refused. Key files are read only here
/// and never kept.
async fn sign_in_with_ssh_keys(
    handle: &mut client::Handle<HostKeyGuard>,
    server: &SftpServer,
    secret: Option<&Secret>,
    ssh_dir: Option<&Path>,
) -> Result<bool, SftpProblem> {
    let user = server.user.as_str();
    let mut offered = Vec::new();
    match connect_agent().await {
        Ok(agent) => {
            if sign_in_with_agent(handle, user, agent, &mut offered).await? {
                return Ok(true);
            }
        }
        Err(e) => log::info!("No ssh-agent to sign in with: {e}"),
    }
    let (mut locked, mut tried_passphrase) = (false, false);
    let files = DEFAULT_KEY_FILES
        .iter()
        .filter_map(|name| ssh_dir.map(|dir| dir.join(name)));
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path).map(Zeroizing::new) else {
            continue;
        };
        // An OpenSSH key shows its public half without the passphrase.
        let already_offered = keys::PrivateKey::from_openssh(text.as_bytes()).is_ok_and(|parsed| {
            offered
                .iter()
                .any(|key| key.key_data() == parsed.public_key().key_data())
        });
        if already_offered {
            continue;
        }
        let key = match open_key_file(&text, secret) {
            KeyFile::Open(key) => key,
            KeyFile::Unlocked(key) => {
                tried_passphrase = true;
                key
            }
            KeyFile::Locked => {
                locked = true;
                continue;
            }
            KeyFile::WrongPassphrase => {
                tried_passphrase = true;
                continue;
            }
            KeyFile::Unreadable(e) => {
                log::info!("Skipping {}: {e}", path.display());
                continue;
            }
        };
        let Ok(hash) = rsa_hash(handle, key.algorithm().is_rsa()).await else {
            continue;
        };
        offered.push(key.public_key().clone());
        if sign_in_with_key(handle, user, key, hash).await? {
            return Ok(true);
        }
    }
    if locked {
        return Err(SftpProblem::NeedsSecret {
            server_id: server.id.clone(),
        });
    }
    if tried_passphrase {
        return Ok(false);
    }
    Err(failed(if offered.is_empty() {
        "No SSH key found: ssh-agent holds none and ~/.ssh has no id_ed25519, id_ecdsa or \
         id_rsa. Create one with ssh-keygen, or choose Key File or Password"
            .to_string()
    } else {
        format!(
            "The server accepted none of your {} SSH key(s) for {user}",
            offered.len()
        )
    }))
}

async fn sign_in(
    handle: &mut client::Handle<HostKeyGuard>,
    server: &SftpServer,
    secret: Option<&Secret>,
    ssh_dir: Option<&Path>,
) -> Result<bool, SftpProblem> {
    match &server.sign_in {
        SignIn::SshKeys => sign_in_with_ssh_keys(handle, server, secret, ssh_dir).await,
        SignIn::KeyFile { path } => {
            let text = Zeroizing::new(
                std::fs::read_to_string(path)
                    .map_err(|e| failed(format!("Could not read the key file: {e}")))?,
            );
            let key = match open_key_file(&text, secret) {
                KeyFile::Open(key) | KeyFile::Unlocked(key) => key,
                KeyFile::Locked => {
                    return Err(SftpProblem::NeedsSecret {
                        server_id: server.id.clone(),
                    });
                }
                KeyFile::WrongPassphrase => return Ok(false),
                KeyFile::Unreadable(e) => {
                    return Err(failed(format!("Could not read the key file: {e}")));
                }
            };
            let hash = rsa_hash(handle, key.algorithm().is_rsa()).await?;
            sign_in_with_key(handle, &server.user, key, hash).await
        }
        SignIn::Password => {
            let Some(secret) = secret else {
                return Err(SftpProblem::NeedsSecret {
                    server_id: server.id.clone(),
                });
            };
            let result = handle
                .authenticate_password(&server.user, secret.as_str())
                .await
                .map_err(connection_error)?;
            Ok(result.success())
        }
    }
}

/// Opens an SFTP session on `folder` of the server. `typed` is a secret the
/// user just typed (remembered in the OS store with `remember`); without
/// one, a remembered secret is used if there is one.
pub async fn connect(
    app_handle: &AppHandle,
    server: &SftpServer,
    folder: &str,
    typed: Option<Secret>,
    remember: bool,
) -> Result<SftpConnection, SftpProblem> {
    let folder = remote_folder(folder).map_err(failed)?;
    let known_hosts =
        read_known_hosts(&known_hosts_paths(app_handle).map_err(failed)?).map_err(failed)?;
    let typed_secret = typed.is_some();
    let secret = match typed {
        Some(secret) => Some(secret),
        None if server.remembers_secret => remembered_secret(server.id.clone()).await,
        None => None,
    };
    let connection = open(
        server,
        folder,
        known_hosts,
        secret.as_ref(),
        user_ssh_dir().as_deref(),
    )
    .await
    .map_err(|problem| match problem {
        SftpProblem::SignInFailed { server_id, .. } => SftpProblem::SignInFailed {
            server_id,
            remembered: secret.is_some() && !typed_secret,
        },
        problem => problem,
    })?;
    // A typed secret replaces a remembered one, or (Remember unticked) removes it.
    let remembered = match secret.filter(|_| typed_secret) {
        Some(secret) if remember => Some(remember_secret(server.id.clone(), secret).await),
        Some(_) if server.remembers_secret => {
            forget_secret(server.id.clone()).await;
            Some(false)
        }
        _ => None,
    };
    if let Some(remembered) = remembered
        && let Err(e) = set_remembers_secret(app_handle, &server.id, remembered)
    {
        log::warn!("Could not note a remembered SFTP secret: {e}");
    }
    Ok(connection)
}

/// Connects, checks the host key against `known_hosts` (the contents of the
/// known_hosts files), signs in with `secret` (and for SSH keys the key files
/// in `ssh_dir`) and opens the SFTP subsystem.
async fn open(
    server: &SftpServer,
    folder: String,
    known_hosts: Vec<String>,
    secret: Option<&Secret>,
    ssh_dir: Option<&Path>,
) -> Result<SftpConnection, SftpProblem> {
    let config = Arc::new(client::Config {
        preferred: preferred_algorithms(&recorded_key_types(
            &known_hosts,
            &server.host,
            server.port,
        )),
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        ..Default::default()
    });
    let refused = Arc::new(Mutex::new(None));
    let guard = HostKeyGuard {
        host: server.host.clone(),
        port: server.port,
        known_hosts,
        refused: refused.clone(),
    };
    let connecting = client::connect(config, (server.host.as_str(), server.port), guard);
    let connected = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| failed(format!("{} did not answer", server.host)))?;
    let mut handle = match connected {
        Ok(handle) => handle,
        Err(error) => {
            let refused = refused.lock().unwrap_or_else(|e| e.into_inner()).take();
            let host = server.host.clone();
            return Err(match refused {
                Some((HostVerdict::Unknown, key)) => SftpProblem::UnknownHost {
                    server_id: server.id.clone(),
                    host,
                    fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
                    key: key.to_openssh().map_err(|e| failed(e.to_string()))?,
                },
                Some((HostVerdict::Changed, _)) => SftpProblem::HostKeyChanged { host },
                Some((HostVerdict::Revoked, _)) => SftpProblem::HostKeyRevoked { host },
                _ => connection_error(error),
            });
        }
    };

    if !sign_in(&mut handle, server, secret, ssh_dir).await? {
        let _ = handle
            .disconnect(russh::Disconnect::ByApplication, "", "")
            .await;
        return Err(SftpProblem::SignInFailed {
            server_id: server.id.clone(),
            remembered: false,
        });
    }

    let sftp = start_sftp(&handle, &server.user).await?;
    Ok(SftpConnection {
        handle,
        sftp,
        folder,
        made_folders: HashSet::new(),
    })
}

/// Asks the server for its SFTP subsystem and waits for the answer, so a
/// refusal is told apart from an SFTP start that went wrong.
async fn start_sftp(
    handle: &client::Handle<HostKeyGuard>,
    user: &str,
) -> Result<SftpSession, SftpProblem> {
    let not_allowed = || {
        failed(format!(
            "The server does not allow SFTP for {user}: its administrator can enable SFTP for this account"
        ))
    };
    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(connection_error)?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(connection_error)?;
    let answer = tokio::time::timeout(CONNECT_TIMEOUT, async {
        loop {
            match channel.wait().await {
                Some(russh::ChannelMsg::Success) => return true,
                Some(
                    russh::ChannelMsg::Failure | russh::ChannelMsg::Eof | russh::ChannelMsg::Close,
                )
                | None => return false,
                Some(_) => {}
            }
        }
    })
    .await
    .map_err(|_| failed("The server did not answer the request for SFTP"))?;
    if !answer {
        return Err(not_allowed());
    }
    use russh_sftp::client::error::Error as SftpError;
    SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| match e {
            // Accepted, then closed at once: a forced command or shell that
            // does not run SFTP for this account.
            SftpError::UnexpectedBehavior(_) | SftpError::IO(_) => not_allowed(),
            SftpError::Timeout => failed("SFTP started but the server did not answer"),
            // Something else came back instead of SFTP.
            e => failed(format!(
                "SFTP did not start properly ({e}). A login script on the server that \
                 prints text (for example in .bashrc) can cause this"
            )),
        })
}

/// Connects to a server and opens its folder, to check the setup.
#[tauri::command]
pub async fn test_sftp_server(
    server_id: String,
    folder: String,
    secret: Option<String>,
    remember_secret: bool,
    app_handle: AppHandle,
) -> Result<(), SftpProblem> {
    let server = find_server(&app_handle, &server_id).map_err(failed)?;
    let connection = connect(
        &app_handle,
        &server,
        &folder,
        secret.map(Zeroizing::new),
        remember_secret,
    )
    .await?;
    let result = match connection.folder.as_str() {
        "" => Ok(()),
        folder => match connection.sftp.metadata(folder).await {
            Ok(metadata) if metadata.is_dir() => Ok(()),
            Ok(_) => Err(failed(format!("{folder} is not a folder"))),
            // Publish creates a missing folder.
            Err(_) => Ok(()),
        },
    };
    connection.close().await;
    result
}

impl SftpConnection {
    /// Whether a file exists at the album's remote folder.
    pub async fn exists(&self, file: &str) -> Result<bool, String> {
        let path = remote_path(&self.folder, file)?;
        self.sftp.try_exists(path).await.map_err(|e| e.to_string())
    }

    /// Creates the folders above `path` that are missing.
    async fn make_parents(&mut self, path: &str) -> Result<(), String> {
        let mut parents: Vec<&str> = path
            .match_indices('/')
            .map(|(index, _)| &path[..index])
            .collect();
        parents.retain(|parent| !parent.is_empty() && !self.made_folders.contains(*parent));
        for parent in parents {
            if !self
                .sftp
                .try_exists(parent)
                .await
                .map_err(|e| e.to_string())?
            {
                self.sftp
                    .create_dir(parent)
                    .await
                    .map_err(|e| format!("Could not create {parent}: {e}"))?;
            }
            self.made_folders.insert(parent.to_string());
        }
        Ok(())
    }

    /// Uploads a rendered file as `file` in the album's folder: written as
    /// `file.part`, then renamed over any earlier version, so the real name
    /// never holds a half-written file.
    pub async fn upload(&mut self, local: &Path, file: &str) -> Result<(), String> {
        let path = remote_path(&self.folder, file)?;
        let part = format!("{path}{PART_SUFFIX}");
        self.make_parents(&path).await?;
        let result = self.write_part(local, &part).await;
        let result = match result {
            Ok(()) => self.replace(&part, &path).await,
            Err(e) => Err(e),
        };
        if result.is_err() {
            let _ = self.sftp.remove_file(part).await;
        }
        result
    }

    async fn write_part(&self, local: &Path, part: &str) -> Result<(), String> {
        let mut source = tokio::fs::File::open(local)
            .await
            .map_err(|e| format!("Could not read {}: {e}", local.display()))?;
        let mut target = self
            .sftp
            .open_with_flags(
                part,
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
            )
            .await
            .map_err(|e| format!("Could not write {part}: {e}"))?;
        tokio::io::copy(&mut source, &mut target)
            .await
            .map_err(|e| format!("Could not upload {part}: {e}"))?;
        target.flush().await.map_err(|e| e.to_string())?;
        target.close().await.map_err(|e| e.to_string())
    }

    async fn replace(&self, part: &str, path: &str) -> Result<(), String> {
        let renamed = self
            .sftp
            .posix_rename(part, path)
            .await
            .map_err(|e| format!("Could not rename {part}: {e}"))?;
        if renamed {
            return Ok(());
        }
        // Without the atomic rename extension: remove the old file first.
        if self
            .sftp
            .try_exists(path)
            .await
            .map_err(|e| e.to_string())?
        {
            self.sftp
                .remove_file(path)
                .await
                .map_err(|e| format!("Could not replace {path}: {e}"))?;
        }
        self.sftp
            .rename(part, path)
            .await
            .map_err(|e| format!("Could not rename {part}: {e}"))
    }

    /// Deletes a published file, then the folders inside the album's folder
    /// it leaves empty. A file already gone counts as deleted.
    pub async fn delete(&self, file: &str) -> Result<(), String> {
        let path = remote_path(&self.folder, file)?;
        if self
            .sftp
            .try_exists(path.as_str())
            .await
            .map_err(|e| e.to_string())?
        {
            self.sftp
                .remove_file(path.as_str())
                .await
                .map_err(|e| format!("Could not delete {path}: {e}"))?;
        }
        let parents = file
            .match_indices('/')
            .map(|(index, _)| &file[..index])
            .rev();
        for parent in parents {
            // Fails, and stops, at the first folder that still holds anything.
            let Ok(parent) = remote_path(&self.folder, parent) else {
                break;
            };
            if self.sftp.remove_dir(parent).await.is_err() {
                break;
            }
        }
        Ok(())
    }

    pub async fn close(self) {
        let _ = self.sftp.close().await;
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "")
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ED25519: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
    const OTHER: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G2sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X";

    fn key(base64: &str) -> PublicKey {
        keys::parse_public_key_base64(base64).unwrap()
    }

    /// A `|1|salt|hash` name for `name`, as `ssh-keygen -H` writes it.
    fn hashed(name: &str) -> String {
        use base64::Engine;
        let salt = [7_u8; 20];
        let mac = Hmac::<Sha1>::new_from_slice(&salt)
            .unwrap()
            .chain_update(name.as_bytes());
        let engine = base64::engine::general_purpose::STANDARD;
        format!(
            "|1|{}|{}",
            engine.encode(salt),
            engine.encode(mac.finalize().into_bytes())
        )
    }

    fn verdict(files: &[&str], host: &str, port: u16, offered: &str) -> HostVerdict {
        let files: Vec<String> = files.iter().map(|file| file.to_string()).collect();
        host_verdict(&files, host, port, &key(offered))
    }

    /// Another library's albums may publish to a server the backup does not have.
    #[test]
    fn a_restored_backup_adds_its_servers_to_the_saved_ones() {
        let server = |id: &str, name: &str| SftpServer {
            id: id.to_string(),
            name: name.to_string(),
            host: "nas.local".to_string(),
            port: 22,
            user: "me".to_string(),
            sign_in: SignIn::SshKeys,
            remembers_secret: false,
        };
        let (backup, saved) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (backup, saved) = (backup.path(), saved.path());
        write_servers(
            &saved.join(SERVERS_FILE),
            vec![server("a", "Now"), server("b", "Other library")],
        )
        .unwrap();
        std::fs::write(saved.join(KNOWN_HOSTS_FILE), "one\ntwo").unwrap();

        // A backup without servers changes nothing.
        merge_saved(backup, saved).unwrap();
        assert_eq!(read_servers(&saved.join(SERVERS_FILE)).unwrap().len(), 2);

        write_servers(&backup.join(SERVERS_FILE), vec![server("a", "Backup")]).unwrap();
        std::fs::write(backup.join(KNOWN_HOSTS_FILE), "two\nthree\n").unwrap();
        merge_saved(backup, saved).unwrap();

        let names: Vec<String> = read_servers(&saved.join(SERVERS_FILE))
            .unwrap()
            .into_iter()
            .map(|server| server.name)
            .collect();
        assert_eq!(names, ["Backup", "Other library"]);
        assert_eq!(
            std::fs::read_to_string(saved.join(KNOWN_HOSTS_FILE)).unwrap(),
            "one\ntwo\nthree\n"
        );
    }

    #[test]
    fn known_hosts_verdicts() {
        let plain = format!("nas.local ssh-ed25519 {ED25519}\n");
        assert_eq!(
            verdict(&[&plain], "nas.local", 22, ED25519),
            HostVerdict::Trusted
        );
        assert_eq!(
            verdict(&[&plain], "NAS.local", 22, ED25519),
            HostVerdict::Trusted
        );
        assert_eq!(
            verdict(&[&plain], "nas.local", 22, OTHER),
            HostVerdict::Changed
        );
        assert_eq!(
            verdict(&[&plain], "other.local", 22, OTHER),
            HostVerdict::Unknown
        );
        // Another port is another host.
        assert_eq!(
            verdict(&[&plain], "nas.local", 2222, OTHER),
            HostVerdict::Unknown
        );
        let ported = format!("[nas.local]:2222 ssh-ed25519 {ED25519}\n");
        assert_eq!(
            verdict(&[&ported], "nas.local", 2222, ED25519),
            HostVerdict::Trusted
        );
        // The app's own file counts as much as the user's.
        assert_eq!(
            verdict(&["", &plain], "nas.local", 22, ED25519),
            HostVerdict::Trusted
        );
        // A key of another type on record still makes a new key "changed".
        let rsa_only = "nas.local ssh-rsa AAAAB3NzaC1yc2E=\n";
        assert_eq!(
            verdict(&[rsa_only], "nas.local", 22, ED25519),
            HostVerdict::Changed
        );
    }

    #[test]
    fn hashed_wildcard_negated_and_revoked_entries() {
        let hashed_line = format!("{} ssh-ed25519 {ED25519}\n", hashed("nas.local"));
        assert_eq!(
            verdict(&[&hashed_line], "nas.local", 22, ED25519),
            HostVerdict::Trusted
        );
        assert_eq!(
            verdict(&[&hashed_line], "nas.local", 22, OTHER),
            HostVerdict::Changed
        );
        let hashed_port = format!("{} ssh-ed25519 {ED25519}\n", hashed("[nas.local]:2222"));
        assert_eq!(
            verdict(&[&hashed_port], "nas.local", 2222, ED25519),
            HostVerdict::Trusted
        );

        let wildcard = format!("*.example.com,!bad.example.com ssh-ed25519 {ED25519}\n");
        assert_eq!(
            verdict(&[&wildcard], "a.example.com", 22, ED25519),
            HostVerdict::Trusted
        );
        assert_eq!(
            verdict(&[&wildcard], "bad.example.com", 22, ED25519),
            HostVerdict::Unknown
        );

        let revoked =
            format!("@revoked * ssh-ed25519 {ED25519}\nnas.local ssh-ed25519 {ED25519}\n");
        assert_eq!(
            verdict(&[&revoked], "nas.local", 22, ED25519),
            HostVerdict::Revoked
        );
        let commented =
            format!("# nas.local ssh-ed25519 {OTHER}\n\nnas.local ssh-ed25519 {ED25519}\n");
        assert_eq!(
            verdict(&[&commented], "nas.local", 22, ED25519),
            HostVerdict::Trusted
        );
        let certificate = format!("@cert-authority *.local ssh-ed25519 {OTHER}\n");
        assert_eq!(
            verdict(&[&certificate], "nas.local", 22, ED25519),
            HostVerdict::Unknown
        );
    }

    #[test]
    fn forgetting_a_host_removes_only_its_plain_lines() {
        let content = format!(
            "nas.local ssh-ed25519 {ED25519}\n# nas.local note\n\
             [nas.local]:2222 ssh-ed25519 {OTHER}\n@revoked * ssh-ed25519 {OTHER}\n\
             other.host ssh-ed25519 {OTHER}\nnas.local ssh-rsa AAAA\n"
        );
        let (kept, removed) = without_host(&content, "nas.local");
        assert_eq!(removed, 2);
        assert_eq!(
            kept,
            format!(
                "# nas.local note\n[nas.local]:2222 ssh-ed25519 {OTHER}\n\
                 @revoked * ssh-ed25519 {OTHER}\nother.host ssh-ed25519 {OTHER}\n"
            )
        );
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("*", "anything"));
        assert!(wildcard_match("192.168.1.?", "192.168.1.5"));
        assert!(!wildcard_match("192.168.1.?", "192.168.1.50"));
        assert!(wildcard_match("*.lan", "nas.lan"));
        assert!(!wildcard_match("*.lan", "nas.lan.evil"));
    }

    #[test]
    fn only_modern_host_key_algorithms_and_recorded_first() {
        let preferred = preferred_algorithms(&["ssh-rsa".to_string()]);
        assert!(!preferred.key.contains(&Algorithm::Rsa { hash: None }));
        assert!(matches!(preferred.key[0], Algorithm::Rsa { hash: Some(_) }));
        assert_eq!(preferred_algorithms(&[]).key[0], Algorithm::Ed25519);
    }

    #[test]
    fn remote_names_stay_inside_the_folder() {
        assert_eq!(remote_folder(" /srv/photos/ ").unwrap(), "/srv/photos");
        assert_eq!(remote_folder("photos//2026").unwrap(), "photos/2026");
        assert_eq!(remote_folder("").unwrap(), "");
        assert_eq!(remote_folder("/").unwrap(), "/");
        assert!(remote_folder("photos/../etc").is_err());
        assert!(remote_folder("a\\b").is_err());

        assert_eq!(remote_path("photos", "a/b.jpg").unwrap(), "photos/a/b.jpg");
        assert_eq!(remote_path("", "b.jpg").unwrap(), "b.jpg");
        assert_eq!(remote_path("/", "b.jpg").unwrap(), "/b.jpg");
        for bad in [
            "",
            "/etc/passwd",
            "../b.jpg",
            "a//b.jpg",
            "a/./b.jpg",
            "a\\b.jpg",
            "b.jpg\n",
        ] {
            assert!(remote_path("photos", bad).is_err(), "{bad:?}");
        }
    }

    fn server() -> SftpServer {
        SftpServer {
            id: "4f1c-9a".into(),
            name: "NAS".into(),
            host: "nas.local".into(),
            port: 22,
            user: "photos".into(),
            sign_in: SignIn::SshKeys,
            remembers_secret: false,
        }
    }

    #[test]
    fn servers_are_validated() {
        assert!(validate_server(&server()).is_ok());
        for host in [
            "",
            "nas local",
            "*.local",
            "-oProxyCommand",
            "a,b",
            "[nas]:22",
            "nas/x",
        ] {
            let host = SftpServer {
                host: host.into(),
                ..server()
            };
            assert!(validate_server(&host).is_err(), "{:?}", host.host);
        }
        assert!(
            validate_server(&SftpServer {
                id: "../x".into(),
                ..server()
            })
            .is_err()
        );
        assert!(
            validate_server(&SftpServer {
                port: 0,
                ..server()
            })
            .is_err()
        );
        assert!(
            validate_server(&SftpServer {
                user: "a b".into(),
                ..server()
            })
            .is_err()
        );
        let relative_key = SftpServer {
            sign_in: SignIn::KeyFile {
                path: "id_ed25519".into(),
            },
            ..server()
        };
        assert!(validate_server(&relative_key).is_err());
    }

    #[test]
    fn server_json_shape() {
        let json = serde_json::to_value(SftpServer {
            sign_in: SignIn::KeyFile { path: "/k".into() },
            ..server()
        })
        .unwrap();
        assert_eq!(json["signIn"]["method"], "keyFile");
        assert_eq!(json["signIn"]["path"], "/k");
        assert_eq!(json["remembersSecret"], false);
        // Servers saved by 1.153.0 with ssh-agent read as SSH keys.
        let old: SignIn = serde_json::from_str(r#"{"method":"agent"}"#).unwrap();
        assert_eq!(old, SignIn::SshKeys);
        let problem = serde_json::to_value(SftpProblem::SignInFailed {
            server_id: "s".into(),
            remembered: true,
        })
        .unwrap();
        assert_eq!(problem["sftp"], "signInFailed");
        assert_eq!(problem["serverId"], "s");
    }

    /// A real SSH server with SFTP over a temporary folder, run in this
    /// process for the end-to-end tests (a system sshd cannot be assumed).
    mod test_server {
        use std::collections::HashMap;
        use std::io::{Seek, SeekFrom, Write};
        use std::path::PathBuf;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        use russh::keys::{PrivateKey, PublicKey};
        use russh::server::{self, Auth, Msg, Session, VerifiedPublicKey};
        use russh::{Channel, ChannelId};
        use russh_sftp::protocol::{
            Attrs, FileAttributes, Handle, OpenFlags, Packet, SftpHandle, SftpString, Status,
            StatusCode, Version,
        };

        pub const USER: &str = "ann";
        pub const PASSWORD: &str = "correct horse";
        /// Signs in with `PASSWORD` like `USER`, but is refused SFTP.
        pub const SHELL_ONLY_USER: &str = "bob";

        pub struct TestServer {
            pub port: u16,
            pub root: tempfile::TempDir,
            /// Sign-in attempts the server has seen.
            pub sign_ins: Arc<AtomicUsize>,
        }

        /// Serves `root` over SFTP on a free local port, signing in `USER`
        /// with `PASSWORD` or `client_key`.
        pub async fn start(host_key: PrivateKey, client_key: PublicKey) -> TestServer {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let root = tempfile::tempdir().unwrap();
            let sign_ins = Arc::new(AtomicUsize::new(0));
            let config = Arc::new(server::Config {
                keys: vec![host_key],
                auth_rejection_time: Duration::ZERO,
                auth_rejection_time_initial: Some(Duration::ZERO),
                ..Default::default()
            });
            let (root_path, counter) = (root.path().to_path_buf(), sign_ins.clone());
            tokio::spawn(async move {
                while let Ok((socket, _)) = listener.accept().await {
                    let config = config.clone();
                    let ssh = SshHandler {
                        root: root_path.clone(),
                        client_key: client_key.clone(),
                        sign_ins: counter.clone(),
                        channels: HashMap::new(),
                        user: None,
                    };
                    tokio::spawn(async move {
                        if let Ok(session) = server::run_stream(config, socket, ssh).await {
                            let _ = session.await;
                        }
                    });
                }
            });
            TestServer {
                port,
                root,
                sign_ins,
            }
        }

        struct SshHandler {
            root: PathBuf,
            client_key: PublicKey,
            sign_ins: Arc<AtomicUsize>,
            channels: HashMap<ChannelId, Channel<Msg>>,
            /// Who signed in.
            user: Option<String>,
        }

        impl SshHandler {
            fn answer(&mut self, user: &str, accepted: bool) -> Auth {
                self.sign_ins.fetch_add(1, Ordering::SeqCst);
                if accepted {
                    self.user = Some(user.to_string());
                    Auth::Accept
                } else {
                    Auth::reject()
                }
            }
        }

        impl server::Handler for SshHandler {
            type Error = russh::Error;

            async fn auth_password(
                &mut self,
                user: &str,
                password: &str,
            ) -> Result<Auth, Self::Error> {
                let known = user == USER || user == SHELL_ONLY_USER;
                Ok(self.answer(user, known && password == PASSWORD))
            }

            async fn auth_publickey(
                &mut self,
                user: &str,
                key: VerifiedPublicKey<'_>,
            ) -> Result<Auth, Self::Error> {
                let accepted =
                    user == USER && key.public_key.key_data() == self.client_key.key_data();
                Ok(self.answer(user, accepted))
            }

            async fn channel_open_session(
                &mut self,
                channel: Channel<Msg>,
                reply: server::ChannelOpenHandle,
                _session: &mut Session,
            ) -> Result<(), Self::Error> {
                self.channels.insert(channel.id(), channel);
                reply.accept().await;
                Ok(())
            }

            async fn subsystem_request(
                &mut self,
                channel_id: ChannelId,
                name: &str,
                session: &mut Session,
            ) -> Result<(), Self::Error> {
                let allowed = name == "sftp" && self.user.as_deref() == Some(USER);
                match self.channels.remove(&channel_id).filter(|_| allowed) {
                    Some(channel) => {
                        session.channel_success(channel_id)?;
                        let files = FolderSftp {
                            root: self.root.clone(),
                            open: HashMap::new(),
                            next_handle: 0,
                        };
                        russh_sftp::server::run(channel.into_stream(), files).await;
                    }
                    None => session.channel_failure(channel_id)?,
                }
                Ok(())
            }
        }

        /// SFTP over a local folder: paths are taken relative to the root.
        struct FolderSftp {
            root: PathBuf,
            open: HashMap<SftpHandle, std::fs::File>,
            next_handle: u32,
        }

        fn ok(id: u32) -> Status {
            Status {
                id,
                status_code: StatusCode::Ok,
                error_message: "Ok".into(),
                language_tag: "en-US".into(),
            }
        }

        fn status(error: std::io::Error) -> StatusCode {
            match error.kind() {
                std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
                _ => StatusCode::Failure,
            }
        }

        /// Reads one SSH string (`u32` length, bytes) off the front of `data`.
        fn take_string(data: &mut &[u8]) -> Option<String> {
            let (length, rest) = data.split_first_chunk::<4>()?;
            let length = u32::from_be_bytes(*length) as usize;
            let text = rest.get(..length)?;
            *data = &rest[length..];
            String::from_utf8(text.to_vec()).ok()
        }

        impl FolderSftp {
            fn path(&self, path: &str) -> PathBuf {
                self.root.join(path.trim_start_matches('/'))
            }

            fn attrs(&self, id: u32, path: &str) -> Result<Attrs, StatusCode> {
                let metadata = std::fs::metadata(self.path(path)).map_err(status)?;
                Ok(Attrs {
                    id,
                    attrs: FileAttributes::from(&metadata),
                })
            }
        }

        impl russh_sftp::server::Handler for FolderSftp {
            type Error = StatusCode;

            fn unimplemented(&self) -> Self::Error {
                StatusCode::OpUnsupported
            }

            async fn init(
                &mut self,
                _: u32,
                _: HashMap<String, String>,
            ) -> Result<Version, Self::Error> {
                let mut version = Version::new();
                version
                    .extensions
                    .insert("posix-rename@openssh.com".into(), "1".into());
                Ok(version)
            }

            async fn open(
                &mut self,
                id: u32,
                filename: SftpString,
                flags: OpenFlags,
                _: FileAttributes,
            ) -> Result<Handle, Self::Error> {
                let file = std::fs::OpenOptions::new()
                    .read(flags.contains(OpenFlags::READ))
                    .write(flags.contains(OpenFlags::WRITE))
                    .create(flags.contains(OpenFlags::CREATE))
                    .truncate(flags.contains(OpenFlags::TRUNCATE))
                    .open(self.path(&filename))
                    .map_err(status)?;
                self.next_handle += 1;
                let handle = SftpHandle::from(&self.next_handle.to_be_bytes());
                self.open.insert(handle.clone(), file);
                Ok(Handle { id, handle })
            }

            async fn write(
                &mut self,
                id: u32,
                handle: SftpHandle,
                offset: u64,
                data: Vec<u8>,
            ) -> Result<Status, Self::Error> {
                let file = self.open.get_mut(&handle).ok_or(StatusCode::Failure)?;
                file.seek(SeekFrom::Start(offset)).map_err(status)?;
                file.write_all(&data).map_err(status)?;
                Ok(ok(id))
            }

            async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
                self.open.remove(&handle).ok_or(StatusCode::Failure)?;
                Ok(ok(id))
            }

            async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
                self.attrs(id, &path)
            }

            async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
                self.attrs(id, &path)
            }

            async fn mkdir(
                &mut self,
                id: u32,
                path: SftpString,
                _: FileAttributes,
            ) -> Result<Status, Self::Error> {
                std::fs::create_dir(self.path(&path)).map_err(status)?;
                Ok(ok(id))
            }

            async fn rmdir(&mut self, id: u32, path: SftpString) -> Result<Status, Self::Error> {
                std::fs::remove_dir(self.path(&path)).map_err(status)?;
                Ok(ok(id))
            }

            async fn remove(&mut self, id: u32, path: SftpString) -> Result<Status, Self::Error> {
                std::fs::remove_file(self.path(&path)).map_err(status)?;
                Ok(ok(id))
            }

            /// Plain SFTP rename: refused when the target exists.
            async fn rename(
                &mut self,
                id: u32,
                from: SftpString,
                to: SftpString,
            ) -> Result<Status, Self::Error> {
                let to = self.path(&to);
                if to.exists() {
                    return Err(StatusCode::Failure);
                }
                std::fs::rename(self.path(&from), to).map_err(status)?;
                Ok(ok(id))
            }

            async fn extended(
                &mut self,
                id: u32,
                request: String,
                data: Vec<u8>,
            ) -> Result<Packet, Self::Error> {
                if request != "posix-rename@openssh.com" {
                    return Err(StatusCode::OpUnsupported);
                }
                let mut data = data.as_slice();
                let from = take_string(&mut data).ok_or(StatusCode::BadMessage)?;
                let to = take_string(&mut data).ok_or(StatusCode::BadMessage)?;
                std::fs::rename(self.path(&from), self.path(&to)).map_err(status)?;
                Ok(Packet::Status(ok(id)))
            }
        }
    }

    mod end_to_end {
        use std::sync::atomic::Ordering;

        use russh::keys::PrivateKey;
        use russh::keys::ssh_key::LineEnding;

        use super::super::*;
        use super::test_server::{self, PASSWORD, SHELL_ONLY_USER, TestServer, USER};

        fn new_key() -> PrivateKey {
            PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()
        }

        fn account(port: u16, sign_in: SignIn) -> SftpServer {
            SftpServer {
                id: "test".into(),
                name: "Test".into(),
                host: "127.0.0.1".into(),
                port,
                user: USER.into(),
                sign_in,
                remembers_secret: false,
            }
        }

        fn known_hosts(port: u16, key: &PublicKey) -> Vec<String> {
            vec![format!(
                "{} {}\n",
                host_pattern("127.0.0.1", port),
                key.to_openssh().unwrap()
            )]
        }

        fn secret(text: &str) -> Secret {
            Zeroizing::new(text.to_string())
        }

        /// A server with a fresh host key, and that key as known_hosts.
        async fn started() -> (TestServer, Vec<String>) {
            let host_key = new_key();
            let known = host_key.public_key().clone();
            let server = test_server::start(host_key, new_key().public_key().clone()).await;
            let known = known_hosts(server.port, &known);
            (server, known)
        }

        #[tokio::test]
        async fn host_keys_are_checked_before_any_secret_is_sent() {
            let host_key = new_key();
            let offered = host_key.public_key().clone();
            let test = test_server::start(host_key, new_key().public_key().clone()).await;
            let account = account(test.port, SignIn::Password);
            let password = secret(PASSWORD);
            let refusal =
                |known: Vec<String>| open(&account, String::new(), known, Some(&password), None);

            match refusal(Vec::new()).await.err().unwrap() {
                SftpProblem::UnknownHost {
                    fingerprint, key, ..
                } => {
                    assert_eq!(
                        fingerprint,
                        offered.fingerprint(HashAlg::Sha256).to_string()
                    );
                    assert_eq!(key, offered.to_openssh().unwrap());
                }
                other => panic!("{other}"),
            }
            let changed = known_hosts(test.port, new_key().public_key());
            assert!(matches!(
                refusal(changed).await.err().unwrap(),
                SftpProblem::HostKeyChanged { .. }
            ));
            let revoked = vec![format!("@revoked * {}\n", offered.to_openssh().unwrap())];
            assert!(matches!(
                refusal(revoked).await.err().unwrap(),
                SftpProblem::HostKeyRevoked { .. }
            ));
            assert_eq!(test.sign_ins.load(Ordering::SeqCst), 0);

            let trusted = known_hosts(test.port, &offered);
            assert!(refusal(trusted).await.is_ok());
            assert_eq!(test.sign_ins.load(Ordering::SeqCst), 1);
        }

        #[tokio::test]
        async fn password_sign_in() {
            let (test, known) = started().await;
            let account = account(test.port, SignIn::Password);
            let attempt = |password: Option<Secret>| {
                let known = known.clone();
                let account = account.clone();
                async move { open(&account, String::new(), known, password.as_ref(), None).await }
            };
            assert!(matches!(
                attempt(None).await.err().unwrap(),
                SftpProblem::NeedsSecret { .. }
            ));
            assert!(matches!(
                attempt(Some(secret("wrong"))).await.err().unwrap(),
                SftpProblem::SignInFailed {
                    remembered: false,
                    ..
                }
            ));
            attempt(Some(secret(PASSWORD))).await.unwrap().close().await;

            // Signed in, but the server refuses SFTP for this account.
            let shell_only = SftpServer {
                user: SHELL_ONLY_USER.into(),
                ..account.clone()
            };
            let refused = open(
                &shell_only,
                String::new(),
                known.clone(),
                Some(&secret(PASSWORD)),
                None,
            )
            .await
            .err()
            .unwrap();
            assert!(
                matches!(&refused, SftpProblem::Failed { message } if message.contains("does not allow SFTP")),
                "{refused}"
            );
        }

        #[tokio::test]
        async fn key_file_sign_in_with_passphrase() {
            let host_key = new_key();
            let known_key = host_key.public_key().clone();
            let client_key = new_key();
            let test = test_server::start(host_key, client_key.public_key().clone()).await;
            let known = known_hosts(test.port, &known_key);
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("id_ed25519");
            let encrypted = client_key.encrypt(&mut rand::rng(), "open sesame").unwrap();
            std::fs::write(
                &path,
                encrypted.to_openssh(LineEnding::LF).unwrap().as_bytes(),
            )
            .unwrap();
            let account = account(
                test.port,
                SignIn::KeyFile {
                    path: path.to_string_lossy().into_owned(),
                },
            );
            let attempt = |passphrase: Option<Secret>| {
                let known = known.clone();
                let account = account.clone();
                async move { open(&account, String::new(), known, passphrase.as_ref(), None).await }
            };
            assert!(matches!(
                attempt(None).await.err().unwrap(),
                SftpProblem::NeedsSecret { .. }
            ));
            assert!(matches!(
                attempt(Some(secret("wrong"))).await.err().unwrap(),
                SftpProblem::SignInFailed { .. }
            ));
            attempt(Some(secret("open sesame")))
                .await
                .unwrap()
                .close()
                .await;
        }

        /// SSH keys sign in like `ssh`: a locked key in the folder is asked
        /// for, an open one just works, and none at all is a plain failure.
        #[tokio::test]
        async fn ssh_keys_sign_in_from_the_ssh_folder() {
            let host_key = new_key();
            let known_key = host_key.public_key().clone();
            let client_key = new_key();
            let test = test_server::start(host_key, client_key.public_key().clone()).await;
            let known = known_hosts(test.port, &known_key);
            let account = account(test.port, SignIn::SshKeys);
            let ssh_dir = tempfile::tempdir().unwrap();
            let attempt = |passphrase: Option<Secret>| {
                let (known, account) = (known.clone(), account.clone());
                let ssh_dir = ssh_dir.path().to_path_buf();
                async move {
                    open(
                        &account,
                        String::new(),
                        known,
                        passphrase.as_ref(),
                        Some(&ssh_dir),
                    )
                    .await
                }
            };
            // An empty folder (ssh-agent may hold keys of this machine,
            // which the test server refuses).
            assert!(matches!(
                attempt(None).await.err().unwrap(),
                SftpProblem::Failed { .. }
            ));

            let key_path = ssh_dir.path().join("id_ed25519");
            let locked = client_key.encrypt(&mut rand::rng(), "open sesame").unwrap();
            std::fs::write(
                &key_path,
                locked.to_openssh(LineEnding::LF).unwrap().as_bytes(),
            )
            .unwrap();
            assert!(matches!(
                attempt(None).await.err().unwrap(),
                SftpProblem::NeedsSecret { .. }
            ));
            assert!(matches!(
                attempt(Some(secret("wrong"))).await.err().unwrap(),
                SftpProblem::SignInFailed { .. }
            ));
            attempt(Some(secret("open sesame")))
                .await
                .unwrap()
                .close()
                .await;

            std::fs::write(
                &key_path,
                client_key.to_openssh(LineEnding::LF).unwrap().as_bytes(),
            )
            .unwrap();
            attempt(None).await.unwrap().close().await;
        }

        #[tokio::test]
        async fn uploads_replace_whole_files_and_deletes_tidy_up() {
            let (test, known) = started().await;
            let account = account(test.port, SignIn::Password);
            let password = secret(PASSWORD);
            let mut connection = open(&account, "albums/trip".into(), known, Some(&password), None)
                .await
                .unwrap();
            let local = tempfile::tempdir().unwrap();
            let rendered = local.path().join("a.jpg");
            let remote = test.root.path().join("albums/trip/day 1/a.jpg");

            std::fs::write(&rendered, b"first").unwrap();
            assert!(!connection.exists("day 1/a.jpg").await.unwrap());
            connection.upload(&rendered, "day 1/a.jpg").await.unwrap();
            assert_eq!(std::fs::read(&remote).unwrap(), b"first");
            assert!(connection.exists("day 1/a.jpg").await.unwrap());

            std::fs::write(&rendered, b"second, longer").unwrap();
            connection.upload(&rendered, "day 1/a.jpg").await.unwrap();
            assert_eq!(std::fs::read(&remote).unwrap(), b"second, longer");
            assert!(!remote.with_file_name("a.jpg.part").exists());

            connection.delete("day 1/a.jpg").await.unwrap();
            assert!(!remote.exists());
            assert!(
                !remote.parent().unwrap().exists(),
                "the emptied folder is removed"
            );
            assert!(
                test.root.path().join("albums/trip").is_dir(),
                "the album folder stays"
            );
            // Deleting a file that is already gone is not an error.
            connection.delete("day 1/a.jpg").await.unwrap();
            assert!(connection.upload(&rendered, "../escape.jpg").await.is_err());
            connection.close().await;
        }
    }
}
