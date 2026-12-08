use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{AppError, AppResult};

const MAX_PROJECT_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub version: u32,
    pub source: MediaReference,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub audio: Option<MediaReference>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaReference {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub source_start_ms: u64,
    pub source_end_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    Zoom {
        start_ms: u64,
        end_ms: u64,
        rect: Rect,
        scale: f32,
    },
    Mask {
        start_ms: u64,
        end_ms: u64,
        rect: Rect,
        #[serde(default = "default_mask_color")]
        color: String,
    },
    Caption {
        start_ms: u64,
        end_ms: u64,
        text: String,
        x: f32,
        y: f32,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn default_mask_color() -> String {
    "#000000".to_owned()
}

#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub project: Project,
    pub source_path: PathBuf,
    pub audio_path: Option<PathBuf>,
}

impl LoadedProject {
    pub fn montage_duration_ms(&self) -> AppResult<u64> {
        self.project.clips.iter().try_fold(0_u64, |total, clip| {
            total
                .checked_add(clip.source_end_ms - clip.source_start_ms)
                .ok_or_else(|| AppError::new("invalid_project", "montage duration overflows"))
        })
    }

    pub fn source_time_at(&self, montage_time_ms: u64) -> Option<u64> {
        let mut montage_start = 0_u64;
        for clip in &self.project.clips {
            let clip_duration = clip.source_end_ms - clip.source_start_ms;
            let montage_end = montage_start.checked_add(clip_duration)?;
            if montage_time_ms >= montage_start && montage_time_ms < montage_end {
                return Some(clip.source_start_ms + (montage_time_ms - montage_start));
            }
            montage_start = montage_end;
        }
        None
    }
}

pub fn load(project_file: &Path) -> AppResult<LoadedProject> {
    let project_path = fs::canonicalize(project_file)
        .map_err(|_| AppError::io("project_not_found", "project file could not be opened"))?;
    let metadata = fs::metadata(&project_path)
        .map_err(|_| AppError::io("project_not_found", "project file could not be opened"))?;
    if !metadata.is_file() || metadata.len() > MAX_PROJECT_BYTES {
        return Err(AppError::new(
            "invalid_project_file",
            "project must be a regular file no larger than 1 MiB",
        ));
    }
    let contents = fs::read_to_string(&project_path)
        .map_err(|_| AppError::io("invalid_project_file", "project must be UTF-8 JSON"))?;
    let project: Project = serde_json::from_str(&contents).map_err(|_| {
        AppError::io(
            "invalid_project",
            "project JSON does not match the v1 schema",
        )
    })?;
    if project.version != 1 {
        return Err(AppError::new(
            "unsupported_project_version",
            "only project version 1 is supported",
        ));
    }

    let parent = project_path.parent().unwrap_or_else(|| Path::new("."));
    let source_path = resolve_media_path(parent, &project.source.path)?;
    let audio_path = project
        .audio
        .as_ref()
        .map(|audio| resolve_media_path(parent, &audio.path))
        .transpose()?;
    validate_structure(&project)?;

    Ok(LoadedProject {
        project,
        source_path,
        audio_path,
    })
}

fn validate_structure(project: &Project) -> AppResult<()> {
    if project.version != 1 {
        return Err(AppError::new(
            "unsupported_project_version",
            "only project version 1 is supported",
        ));
    }
    if project.clips.is_empty() {
        return Err(AppError::new(
            "invalid_project",
            "project must contain at least one clip",
        ));
    }
    for clip in &project.clips {
        if clip.source_end_ms <= clip.source_start_ms {
            return Err(AppError::new(
                "invalid_project",
                "clip source_end_ms must be greater than source_start_ms",
            ));
        }
    }
    let duration = project.clips.iter().try_fold(0_u64, |total, clip| {
        total
            .checked_add(clip.source_end_ms - clip.source_start_ms)
            .ok_or_else(|| AppError::new("invalid_project", "montage duration overflows"))
    })?;
    for effect in &project.effects {
        let (start_ms, end_ms) = match effect {
            Effect::Zoom {
                start_ms, end_ms, ..
            }
            | Effect::Mask {
                start_ms, end_ms, ..
            }
            | Effect::Caption {
                start_ms, end_ms, ..
            } => (*start_ms, *end_ms),
        };
        if end_ms <= start_ms || end_ms > duration {
            return Err(AppError::new(
                "invalid_project",
                "effects must use non-empty half-open ranges within montage time",
            ));
        }
        match effect {
            Effect::Zoom { rect, scale, .. } => {
                validate_rect(*rect)?;
                if !(1.0..=4.0).contains(scale) {
                    return Err(AppError::new(
                        "invalid_project",
                        "zoom scale must be from 1 to 4",
                    ));
                }
            }
            Effect::Mask { rect, color, .. } => {
                validate_rect(*rect)?;
                if !valid_color(color) {
                    return Err(AppError::new(
                        "invalid_project",
                        "mask color must be a #RRGGBB value",
                    ));
                }
            }
            Effect::Caption { text, x, y, .. } => {
                if text.trim().is_empty() || !unit(*x) || !unit(*y) {
                    return Err(AppError::new(
                        "invalid_project",
                        "caption text and normalized position are invalid",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn validate_rect(rect: Rect) -> AppResult<()> {
    if !unit(rect.x)
        || !unit(rect.y)
        || !positive_unit(rect.width)
        || !positive_unit(rect.height)
        || rect.x + rect.width > 1.0
        || rect.y + rect.height > 1.0
    {
        return Err(AppError::new(
            "invalid_project",
            "effect rectangles must fit within normalized 0..1 coordinates",
        ));
    }
    Ok(())
}

fn unit(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

fn positive_unit(value: f32) -> bool {
    value.is_finite() && value > 0.0 && value <= 1.0
}

fn valid_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn resolve_media_path(project_dir: &Path, path: &str) -> AppResult<PathBuf> {
    if path.is_empty() || path.contains('\0') || has_uri_scheme(path) || is_network_path_text(path)
    {
        return Err(AppError::new(
            "non_local_source",
            "media references must be ordinary local file paths",
        ));
    }
    let supplied = Path::new(path);
    let resolved = if supplied.is_absolute() {
        supplied.to_path_buf()
    } else {
        project_dir.join(supplied)
    };
    let canonical = fs::canonicalize(resolved)
        .map_err(|_| AppError::io("source_not_found", "media file could not be opened"))?;
    if is_network_path(&canonical) {
        return Err(AppError::new(
            "non_local_source",
            "media references must resolve to ordinary local files",
        ));
    }
    let metadata = fs::metadata(&canonical)
        .map_err(|_| AppError::io("source_not_found", "media file could not be opened"))?;
    if !metadata.is_file() {
        return Err(AppError::new(
            "invalid_media_file",
            "media reference must resolve to a regular file",
        ));
    }
    Ok(canonical)
}

fn has_uri_scheme(path: &str) -> bool {
    if let Some((scheme, _)) = path.split_once(':') {
        let is_windows_drive = scheme.len() == 1
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && path
                .as_bytes()
                .get(2)
                .is_some_and(|byte| matches!(byte, b'/' | b'\\'));
        if is_windows_drive {
            return false;
        }
        return !scheme.is_empty()
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-'));
    }
    false
}

fn is_network_path(path: &Path) -> bool {
    is_network_path_text(&path.as_os_str().to_string_lossy())
}

fn is_network_path_text(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.starts_with("\\\\?\\unc\\") || lower.starts_with("\\\\.\\") {
        return true;
    }
    if let Some(local) = lower.strip_prefix("\\\\?\\") {
        let bytes = local.as_bytes();
        return !(bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'));
    }
    path.starts_with("\\\\") || path.starts_with("//")
}

#[cfg(test)]
mod tests {
    use super::is_network_path_text;

    #[test]
    fn windows_unc_and_device_paths_are_rejected_but_local_extended_drive_is_allowed() {
        assert!(is_network_path_text(r"\\server\share\clip.webm"));
        assert!(is_network_path_text(r"\\?\UNC\server\share\clip.webm"));
        assert!(is_network_path_text(r"\\.\pipe\ffmpeg"));
        assert!(!is_network_path_text(r"\\?\C:\Users\demo\clip.webm"));
    }
}
