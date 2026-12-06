// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Named parsing-profile store backed by one JSON file.
//!
//! The store is the reusable app-level registry; a session will embed its own
//! profile later (Stage 3) for reproducibility. The config directory is
//! resolved without a `dirs` dependency: `VVV_CONFIG_DIR` wins, then
//! `%APPDATA%\vvv` on Windows, then `$XDG_CONFIG_HOME/vvv` or
//! `~/.config/vvv` on Unix, with the system temp directory as a last resort.
//!
//! The `*_at` functions take an explicit path so tests never touch the user's
//! real config directory or mutate process environment.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::profile::ParsingProfile;

const FILE_NAME: &str = "profiles.json";

/// Resolves the `vvv` config directory.
#[must_use]
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VVV_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("vvv");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("vvv");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("vvv");
        }
    }
    std::env::temp_dir().join("vvv")
}

/// Default path of the profiles file.
#[must_use]
pub fn path() -> PathBuf {
    config_dir().join(FILE_NAME)
}

/// Error from reading or writing the profile store.
#[derive(Debug)]
pub enum StoreError {
    /// The file could not be read or written.
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Operating-system error message.
        message: String,
    },
    /// The file does not contain a valid profile list.
    Json {
        /// Path that failed.
        path: PathBuf,
        /// Serialization error message.
        message: String,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "cannot access {}: {message}", path.display()),
            Self::Json { path, message } => write!(f, "invalid {}: {message}", path.display()),
        }
    }
}

impl std::error::Error for StoreError {}

/// Loads all profiles from the default store.
///
/// # Errors
///
/// [`StoreError`] when the file exists but cannot be read or decoded.
pub fn load() -> Result<Vec<ParsingProfile>, StoreError> {
    load_from(&path())
}

/// Loads all profiles from an explicit file; a missing file is an empty list.
///
/// # Errors
///
/// [`StoreError`] when the file exists but cannot be read or decoded.
pub fn load_from(path: &Path) -> Result<Vec<ParsingProfile>, StoreError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(path, &error)),
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&text).map_err(|error| StoreError::Json {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Writes all profiles to the default store, creating parent directories.
///
/// # Errors
///
/// [`StoreError`] when the directory or file cannot be written.
pub fn save(profiles: &[ParsingProfile]) -> Result<(), StoreError> {
    save_to(&path(), profiles)
}

/// Writes all profiles to an explicit file, creating parent directories.
///
/// # Errors
///
/// [`StoreError`] when the directory or file cannot be written.
pub fn save_to(path: &Path, profiles: &[ParsingProfile]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| io_error(parent, &error))?;
    }
    let text = serde_json::to_string_pretty(profiles).map_err(|error| StoreError::Json {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    fs::write(path, text).map_err(|error| io_error(path, &error))
}

/// Finds a profile by name in the default store.
///
/// # Errors
///
/// [`StoreError`] when the file exists but cannot be read or decoded.
pub fn find(name: &str) -> Result<Option<ParsingProfile>, StoreError> {
    find_in(&path(), name)
}

/// Finds a profile by name in an explicit file.
///
/// # Errors
///
/// [`StoreError`] when the file exists but cannot be read or decoded.
pub fn find_in(path: &Path, name: &str) -> Result<Option<ParsingProfile>, StoreError> {
    Ok(load_from(path)?
        .into_iter()
        .find(|profile| profile.name == name))
}

/// Inserts or replaces a profile by name in the default store.
///
/// # Errors
///
/// [`StoreError`] when the file cannot be read or written.
pub fn upsert(profile: ParsingProfile) -> Result<(), StoreError> {
    upsert_at(&path(), profile)
}

/// Inserts or replaces a profile by name in an explicit file.
///
/// # Errors
///
/// [`StoreError`] when the file cannot be read or written.
pub fn upsert_at(path: &Path, profile: ParsingProfile) -> Result<(), StoreError> {
    let mut profiles = load_from(path)?;
    profiles.retain(|existing| existing.name != profile.name);
    profiles.push(profile);
    profiles.sort_by(|left, right| left.name.cmp(&right.name));
    save_to(path, &profiles)
}

/// Deletes a profile by name from the default store.
///
/// # Errors
///
/// [`StoreError`] when the file cannot be read or written.
pub fn delete(name: &str) -> Result<bool, StoreError> {
    delete_at(&path(), name)
}

/// Deletes a profile by name from an explicit file; returns whether it existed.
///
/// # Errors
///
/// [`StoreError`] when the file cannot be read or written.
pub fn delete_at(path: &Path, name: &str) -> Result<bool, StoreError> {
    let mut profiles = load_from(path)?;
    let before = profiles.len();
    profiles.retain(|profile| profile.name != name);
    if profiles.len() == before {
        return Ok(false);
    }
    save_to(path, &profiles)?;
    Ok(true)
}

/// Generates a UUID-shaped identifier for a newly saved profile.
#[must_use]
pub fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let seed = nanos ^ u128::from(std::process::id());
    let hex = format!("{seed:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn io_error(path: &Path, error: &std::io::Error) -> StoreError {
    StoreError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn temp_store(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vvv-profiles-{}-{name}.json", std::process::id()))
    }

    fn profile(name: &str, id: &str) -> ParsingProfile {
        ParsingProfile {
            name: name.to_string(),
            id: id.to_string(),
            ..ParsingProfile::default()
        }
    }

    #[test]
    fn missing_file_loads_as_empty() -> TestResult {
        let path = temp_store("missing");
        let _ = fs::remove_file(&path);
        assert!(load_from(&path)?.is_empty());
        Ok(())
    }

    #[test]
    fn save_and_load_round_trip() -> TestResult {
        let path = temp_store("round-trip");
        let profiles = [profile("btc", "a"), profile("fx", "b")];
        save_to(&path, &profiles)?;
        let loaded = load_from(&path)?;
        let _ = fs::remove_file(&path);
        assert_eq!(loaded, profiles);
        Ok(())
    }

    #[test]
    fn upsert_replaces_by_name_and_sorts() -> TestResult {
        let path = temp_store("upsert");
        upsert_at(&path, profile("zeta", "1"))?;
        upsert_at(&path, profile("alpha", "2"))?;
        upsert_at(&path, profile("zeta", "3"))?;
        let loaded = load_from(&path)?;
        let _ = fs::remove_file(&path);
        assert_eq!(
            loaded.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );
        assert_eq!(loaded[1].id, "3");
        Ok(())
    }

    #[test]
    fn find_and_delete_by_name() -> TestResult {
        let path = temp_store("delete");
        upsert_at(&path, profile("btc", "1"))?;
        assert_eq!(
            find_in(&path, "btc")?.map(|profile| profile.id),
            Some("1".to_string())
        );
        assert!(delete_at(&path, "btc")?);
        assert!(!delete_at(&path, "btc")?);
        assert!(find_in(&path, "btc")?.is_none());
        let _ = fs::remove_file(&path);
        Ok(())
    }

    #[test]
    fn new_id_is_uuid_shaped() {
        let id = new_id();
        assert_eq!(id.len(), 36);
        assert_eq!(id.match_indices('-').count(), 4);
    }
}
