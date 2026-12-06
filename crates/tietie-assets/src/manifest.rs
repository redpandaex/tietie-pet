use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 对应 `assets/sprites.toml` 的根结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpriteManifest {
    pub version: u32,
    pub canvas_size: u32,
    pub baseline_y: u32,
    #[serde(default = "default_facing")]
    pub default_facing: String,
    #[serde(default)]
    pub characters: HashMap<String, CharacterManifest>,
    #[serde(default)]
    pub duo: Option<DuoManifest>,
}

fn default_facing() -> String {
    "right".to_string()
}

impl Default for SpriteManifest {
    fn default() -> Self {
        Self {
            version: 1,
            canvas_size: 256,
            baseline_y: 236,
            default_facing: default_facing(),
            characters: HashMap::new(),
            duo: None,
        }
    }
}

impl SpriteManifest {
    pub fn load_from_file(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("failed to read sprite manifest {}", path.display()))?;
        let manifest: Self = toml::from_str(&content)
            .with_context(|| format!("failed to parse sprite manifest {}", path.display()))?;
        Ok(manifest)
    }

    pub fn load_or_default(assets_root: &Path) -> Self {
        let path = assets_root.join("sprites.toml");
        Self::load_from_file(&path).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterManifest {
    pub display_name: String,
    pub species: String,
    #[serde(default)]
    pub clips: HashMap<String, ClipSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuoManifest {
    #[serde(default)]
    pub clips: HashMap<String, ClipSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipSpec {
    pub fps: f32,
    #[serde(default = "default_looping")]
    pub looping: bool,
    pub canvas_width: Option<u32>,
    pub canvas_height: Option<u32>,
    pub baseline_y: Option<u32>,
    #[serde(default)]
    pub frames: Vec<String>,
}

fn default_looping() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_workspace_sprites_toml() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("sprites.toml");
        let manifest = SpriteManifest::load_from_file(&path).expect("sprites.toml should parse");
        assert_eq!(manifest.canvas_size, 256);
        assert_eq!(manifest.baseline_y, 236);
        assert!(manifest.characters.contains_key("yier"));
        assert!(manifest.characters.contains_key("bubu"));
        let assets_dir = path.parent().expect("assets dir");
        for kind in ["yier", "bubu"] {
            let char_spec = &manifest.characters[kind];
            assert_eq!(char_spec.clips["walk"].frames.len(), 8);
            assert_eq!(char_spec.clips["happy"].frames.len(), 4);
            assert_eq!(char_spec.clips["drag"].frames.len(), 4);
            assert_eq!(char_spec.clips["type_normal"].frames.len(), 4);
            assert_eq!(char_spec.clips["type_fast"].frames.len(), 4);
            assert_eq!(char_spec.clips["type_sweat"].frames.len(), 4);
            for clip in char_spec.clips.values() {
                for rel in &clip.frames {
                    assert!(
                        assets_dir.join(rel).exists(),
                        "missing sprite frame: {rel}"
                    );
                }
            }
        }
        let duo = manifest.duo.as_ref().expect("duo manifest should exist");
        assert_eq!(duo.clips["type_normal"].frames.len(), 4);
        assert_eq!(duo.clips["type_sweat"].frames.len(), 4);
        for clip in duo.clips.values() {
            for rel in &clip.frames {
                assert!(
                    assets_dir.join(rel).exists(),
                    "missing duo sprite frame: {rel}"
                );
            }
        }
    }
}
