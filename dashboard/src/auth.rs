//! One password for one person: its hash, the sessions, and the wait after
//! wrong passwords. Neither the password nor the sessions are kept readable.

use anyhow::{Context, Result, ensure};
use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Write,
    net::IpAddr,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};
use subtle::ConstantTimeEq;

pub const SHORTEST: usize = 12;
const LONGEST: usize = 256;
const DAY: i64 = 24 * 3600;
/// A session ends after that long without a visit, or anyway after `SESSION_MAX`.
pub const SESSION_IDLE: i64 = 30 * DAY;
const SESSION_MAX: i64 = 180 * DAY;
const SESSIONS: usize = 20;
/// Wrong passwords without a wait. Typing mistakes happen.
const FREE_TRIES: u32 = 3;
const LONGEST_WAIT: i64 = 15 * 60;
const ADDRESSES: usize = 10_000;

fn argon() -> Argon2<'static> {
    // 64 MiB and three passes: slow for a thief, and one at a time for the server.
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(64 * 1024, 3, 1, None).expect("valid parameters"))
}

fn random() -> Result<[u8; 32]> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(bytes)
}

fn digest(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part.len().to_le_bytes());
        hash.update(part);
    }
    BASE64_URL_SAFE_NO_PAD.encode(hash.finalize())
}

/// Replaces the file at once. Nobody else on the machine may read it.
fn save(path: &Path, content: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
    file.write_all(content)?;
    file.sync_all()?;
    std::fs::rename(&part, path)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Session {
    /// Hash of the token that only the browser knows.
    token: String,
    /// The password it was opened with. Another password ends it.
    password: String,
    opened: i64,
    seen: i64,
}

#[derive(Default)]
struct Tries {
    wrong: u32,
    /// Refused without a look until then.
    until: i64,
    last: i64,
}

pub struct Auth {
    folder: PathBuf,
    sessions: Mutex<Vec<Session>>,
    tries: Mutex<HashMap<IpAddr, Tries>>,
}

impl Auth {
    pub fn open(folder: &Path) -> Result<Self> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        let sessions = match std::fs::read(folder.join("sessions.json")) {
            // A damaged file only asks for the password again.
            Ok(text) => serde_json::from_slice(&text).unwrap_or_default(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).context("cannot read the sessions"),
        };
        Ok(Self { folder: folder.to_owned(), sessions: Mutex::new(sessions), tries: Mutex::default() })
    }

    fn password_file(&self) -> PathBuf {
        self.folder.join("password")
    }

    pub fn set_password(&self, password: &str) -> Result<()> {
        ensure!(password.chars().count() >= SHORTEST, "the password needs at least {SHORTEST} characters");
        ensure!(password.len() <= LONGEST, "the password is too long");
        let salt = SaltString::encode_b64(&random()?[..16]).map_err(|e| anyhow::anyhow!("{e}"))?;
        let hash = argon().hash_password(password.as_bytes(), &salt).map_err(|e| anyhow::anyhow!("{e}"))?;
        save(&self.password_file(), hash.to_string().as_bytes()).context("cannot save the password")
    }

    fn hash(&self) -> Option<String> {
        std::fs::read_to_string(self.password_file()).ok()
    }

    pub fn has_password(&self) -> bool {
        self.hash().is_some()
    }

    /// Slow on purpose.
    pub fn check(&self, password: &str) -> bool {
        let Some(hash) = self.hash().filter(|_| password.len() <= LONGEST) else { return false };
        PasswordHash::new(&hash).is_ok_and(|hash| argon().verify_password(password.as_bytes(), &hash).is_ok())
    }

    /// Counts a try as wrong before it is checked, so that many at once gain
    /// nothing. Gives the seconds to wait when it must not be checked.
    pub fn start_try(&self, from: IpAddr, now: i64) -> Result<(), i64> {
        let mut all = self.tries.lock().unwrap();
        if all.len() >= ADDRESSES {
            all.retain(|_, t| t.until > now);
        }
        let tries = all.entry(network(from)).or_default();
        if tries.until > now {
            return Err(tries.until - now);
        }
        if now - tries.last > DAY {
            tries.wrong = 0;
        }
        tries.wrong += 1;
        tries.last = now;
        if tries.wrong >= FREE_TRIES {
            tries.until = now + (5 << (tries.wrong - FREE_TRIES).min(10)).min(LONGEST_WAIT);
        }
        Ok(())
    }

    /// Opens a session after the right password. The token goes to the browser.
    pub fn sign_in(&self, from: IpAddr, now: i64) -> Result<String> {
        self.tries.lock().unwrap().remove(&network(from));
        let token = BASE64_URL_SAFE_NO_PAD.encode(random()?);
        let password = digest(&[&self.hash().context("no password is set")?]);
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|s| s.password == password && alive(s, now));
        if sessions.len() >= SESSIONS {
            let oldest = sessions.iter().enumerate().min_by_key(|(_, s)| s.seen).map_or(0, |(i, _)| i);
            sessions.remove(oldest);
        }
        sessions.push(Session { token: digest(&[&token]), password, opened: now, seen: now });
        self.save_sessions(&sessions)?;
        Ok(token)
    }

    pub fn signed_in(&self, token: &str, now: i64) -> bool {
        let Some(hash) = self.hash() else { return false };
        let (token, password) = (digest(&[token]), digest(&[&hash]));
        let mut sessions = self.sessions.lock().unwrap();
        let found = sessions
            .iter_mut()
            .find(|s| bool::from(s.token.as_bytes().ct_eq(token.as_bytes())))
            .filter(|s| s.password == password && alive(s, now));
        let Some(session) = found else { return false };
        // The page asks for news every few seconds: the disk hears of it once a day.
        if now - session.seen > DAY {
            session.seen = now;
            if let Err(e) = self.save_sessions(&sessions) {
                eprintln!("the sessions are not saved: {e:#}");
            }
        }
        true
    }

    pub fn sign_out(&self, token: &str) -> Result<()> {
        let token = digest(&[token]);
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|s| s.token != token);
        self.save_sessions(&sessions)
    }

    fn save_sessions(&self, sessions: &[Session]) -> Result<()> {
        save(&self.folder.join("sessions.json"), &serde_json::to_vec(sessions)?).context("cannot save the sessions")
    }
}

fn alive(session: &Session, now: i64) -> bool {
    now - session.seen < SESSION_IDLE && now - session.opened < SESSION_MAX
}

/// Goes with every form of a session. Another site cannot know it.
pub fn form_key(token: &str) -> String {
    digest(&["form", token])
}

pub fn same(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// One home has a whole range of IPv6 addresses.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) >> 64 << 64).into()),
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1));

    fn auth() -> (tempfile::TempDir, Auth) {
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("data")).unwrap();
        (dir, auth)
    }

    #[test]
    fn wrong_passwords_wait_longer_and_longer() {
        let (_dir, auth) = auth();
        for _ in 0..3 {
            assert_eq!(auth.start_try(HOME, 1000), Ok(()));
        }
        assert_eq!(auth.start_try(HOME, 1000), Err(5));
        assert_eq!(auth.start_try(HOME, 1005), Ok(()));
        assert_eq!(auth.start_try(HOME, 1005), Err(10));
        let mut now = 2000;
        for _ in 0..40 {
            now += auth.start_try(HOME, now).err().unwrap_or(0);
        }
        auth.start_try(HOME, now + 900).unwrap();
        assert_eq!(auth.start_try(HOME, now + 900), Err(LONGEST_WAIT));
        // Others are not concerned, except the same home in IPv6.
        assert_eq!(auth.start_try("192.0.2.2".parse().unwrap(), now), Ok(()));
        for i in 0..3 {
            auth.start_try(format!("2001:db8::{i}").parse().unwrap(), 0).unwrap();
        }
        assert!(auth.start_try("2001:db8::9".parse().unwrap(), 0).is_err());
        assert!(auth.start_try("2001:db8:1::9".parse().unwrap(), 0).is_ok());
    }

    #[test]
    fn sessions_end() {
        let (_dir, auth) = auth();
        assert!(auth.set_password("too short").is_err());
        assert!(!auth.check(""));
        auth.set_password("correct horse battery").unwrap();
        assert!(auth.check("correct horse battery") && !auth.check("correct horse batterY"));
        let token = auth.sign_in(HOME, 0).unwrap();
        assert!(auth.signed_in(&token, 10) && !auth.signed_in("other", 10));
        // Kept after a restart, without the token itself.
        let again = Auth::open(&auth.folder).unwrap();
        assert!(again.signed_in(&token, 10));
        assert!(!std::fs::read_to_string(auth.folder.join("sessions.json")).unwrap().contains(&token));
        assert!(!again.signed_in(&token, SESSION_IDLE));
        // Each visit makes it last, not for ever.
        let mut now = 0;
        while auth.signed_in(&token, now) {
            now += 20 * DAY;
        }
        assert_eq!(now, SESSION_MAX);
        let token = auth.sign_in(HOME, 0).unwrap();
        auth.set_password("another long password").unwrap();
        assert!(!auth.signed_in(&token, 1));
        let token = auth.sign_in(HOME, 0).unwrap();
        auth.sign_out(&token).unwrap();
        assert!(!auth.signed_in(&token, 1));
    }
}
