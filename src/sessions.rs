use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(crate) const SESSION_LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Default, Deserialize, Serialize)]
struct SavedSessions {
    origin: String,
    expires_at: HashMap<String, u64>,
}

pub(crate) struct SessionStore {
    path: PathBuf,
    lock: PathBuf,
}

type StorageError = Box<dyn Error + Send + Sync>;

impl SessionStore {
    pub(crate) fn new(config_path: &Path) -> Self {
        Self {
            path: config_path.with_extension("sessions.toml"),
            lock: config_path.with_extension("sessions.lock"),
        }
    }

    pub(crate) fn contains(&self, origin: &str, token: &str) -> Result<bool, StorageError> {
        if token.len() != 48 || !token.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Ok(false);
        }
        let saved = self.read(origin)?;
        let now = unix_time()?;
        Ok(saved
            .expires_at
            .get(&token_hash(token))
            .is_some_and(|expiry| *expiry > now))
    }

    pub(crate) fn insert(&self, origin: &str, token: &str) -> Result<(), StorageError> {
        let _lock = self.lock_writes()?;
        let mut saved = self.read(origin)?;
        let now = unix_time()?;
        saved.expires_at.retain(|_, expiry| *expiry > now);
        saved
            .expires_at
            .insert(token_hash(token), now + SESSION_LIFETIME.as_secs());
        self.write(&saved)
    }

    pub(crate) fn revoke(&self, origin: &str) -> Result<(), StorageError> {
        let _lock = self.lock_writes()?;
        self.write(&SavedSessions {
            origin: origin.to_owned(),
            ..Default::default()
        })
    }

    fn lock_writes(&self) -> io::Result<File> {
        // Lock a separate file so atomic replacement does not change the lock's inode.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&self.lock)?;
        file.lock()?;
        Ok(file)
    }

    fn read(&self, origin: &str) -> Result<SavedSessions, StorageError> {
        match fs::read_to_string(&self.path) {
            Ok(data) => {
                let saved: SavedSessions = toml::from_str(&data)?;
                if saved.origin == origin {
                    return Ok(saved);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        Ok(SavedSessions {
            origin: origin.to_owned(),
            ..Default::default()
        })
    }

    fn write(&self, saved: &SavedSessions) -> Result<(), StorageError> {
        let text = toml::to_string(saved)?;
        replace_file(&self.path, text.as_bytes())?;
        Ok(())
    }
}

pub(crate) fn replace_file(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn token_hash(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

fn unix_time() -> Result<u64, std::time::SystemTimeError> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
