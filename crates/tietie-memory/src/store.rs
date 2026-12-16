use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::SaveState;

/// 本地存档后端抽象（Phase 0 使用 JSON 文件，Phase 1 可无缝切换 SQLite）。
pub trait ProfileStore {
    fn load(&self) -> Result<SaveState>;
    fn save(&self, state: &SaveState) -> Result<()>;
}

/// 轻量级零原生依赖的本地 JSON 存档实现。
#[derive(Debug, Clone)]
pub struct JsonProfileStore {
    path: PathBuf,
}

impl JsonProfileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_app_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("tietie-pet").join("profile.json");
        }
        PathBuf::from("data").join("profile.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ProfileStore for JsonProfileStore {
    fn load(&self) -> Result<SaveState> {
        if !self.path.exists() {
            return Ok(SaveState::default());
        }
        let raw = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read profile at {}", self.path.display()))?;
        let state = serde_json::from_str(&raw)
            .with_context(|| format!("failed to parse profile at {}", self.path.display()))?;
        Ok(state)
    }

    fn save(&self, state: &SaveState) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create profile directory {}", parent.display())
            })?;
        }
        let json = serde_json::to_string_pretty(state)?;
        let tmp_path = self.path.with_extension("json.tmp");
        fs::write(&tmp_path, json)
            .with_context(|| format!("failed to write temp profile at {}", tmp_path.display()))?;
        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err).with_context(|| {
                format!(
                    "failed to replace profile at {} from {}",
                    self.path.display(),
                    tmp_path.display()
                )
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_store_roundtrip() {
        let path = std::env::temp_dir().join("tietie-pet-test-profile.json");
        let _ = fs::remove_file(&path);

        let store = JsonProfileStore::new(&path);
        let mut state = SaveState::default();
        state.growth.record_pat();
        store.save(&state).expect("save should succeed");

        let loaded = store.load().expect("load should succeed");
        assert_eq!(loaded, state);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn corrupt_profile_returns_error_instead_of_silently_resetting() {
        let path = std::env::temp_dir().join("tietie-pet-test-corrupt-profile.json");
        let _ = fs::remove_file(&path);
        fs::write(&path, "{ invalid json").expect("write corrupt fixture");

        let store = JsonProfileStore::new(&path);
        assert!(store.load().is_err());

        let _ = fs::remove_file(&path);
    }
}
