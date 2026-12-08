use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::Value;

use crate::error::{AppError, AppResult};

const INPUT_FORMATS: &str = "matroska,webm,mov,mp4,avi,mpeg,mp3,wav,ogg,flac";

#[derive(Debug)]
pub struct ToolStatus {
    pub available: bool,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeMode {
    Realtime,
    Offline,
}

#[derive(Debug, Clone, Copy)]
pub struct EncoderOptions {
    pub mode: EncodeMode,
    pub isolate_console: bool,
}

pub fn resolve_tool(tool: &str) -> Option<PathBuf> {
    let path_value = std::env::var_os("PATH")?;
    let current_dir = std::env::current_dir().ok()?;
    find_tool_in_path(tool, &path_value, &current_dir)
}

fn find_tool_in_path(tool: &str, path_value: &OsStr, current_dir: &Path) -> Option<PathBuf> {
    let current_dir = fs::canonicalize(current_dir).ok()?;
    let executable = if cfg!(windows) && !tool.to_ascii_lowercase().ends_with(".exe") {
        format!("{tool}.exe")
    } else {
        tool.to_owned()
    };
    for entry in std::env::split_paths(path_value) {
        if !entry.is_absolute() {
            continue;
        }
        let Ok(directory) = fs::canonicalize(entry) else {
            continue;
        };
        if same_path(&directory, &current_dir) {
            continue;
        }
        if is_network_path(&directory) {
            continue;
        }
        let candidate = directory.join(&executable);
        let Ok(candidate) = fs::canonicalize(candidate) else {
            continue;
        };
        if candidate.is_file()
            && !candidate
                .parent()
                .is_some_and(|parent| same_path(parent, &current_dir))
            && !is_network_path(&candidate)
        {
            return Some(candidate);
        }
    }
    None
}

fn same_path(path: &Path, base: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = path.to_string_lossy().to_ascii_lowercase();
        path == base.to_string_lossy().to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        path == base
    }
}

#[cfg(test)]
mod tool_resolution_tests {
    use super::find_tool_in_path;
    use std::{ffi::OsStr, fs, path::Path};

    #[test]
    fn skips_relative_and_current_directory_path_entries() {
        let sandbox = tempfile::tempdir().unwrap();
        let cwd = sandbox.path().join("work");
        let trusted = sandbox.path().join("trusted");
        fs::create_dir_all(&cwd).unwrap();
        fs::create_dir_all(&trusted).unwrap();
        let executable = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        fs::write(cwd.join(executable), b"not executed").unwrap();
        fs::write(trusted.join(executable), b"not executed").unwrap();

        let entries = std::env::join_paths([OsStr::new("."), cwd.as_os_str()]).unwrap();
        assert!(find_tool_in_path("ffmpeg", &entries, &cwd).is_none());

        let entries = std::env::join_paths([cwd.as_os_str(), trusted.as_os_str()]).unwrap();
        assert_eq!(
            find_tool_in_path("ffmpeg", &entries, &cwd).as_deref(),
            fs::canonicalize(trusted.join(executable)).ok().as_deref()
        );
        assert!(Path::new(&find_tool_in_path("ffmpeg", &entries, &cwd).unwrap()).is_absolute());
    }
}

fn isolate_from_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW keeps this FFmpeg process out of the user's console
        // process group while stdin/stdout pipes continue carrying media data.
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

fn is_network_path(path: &Path) -> bool {
    let value = path.as_os_str().to_string_lossy();
    is_network_path_text(&value)
}

fn is_network_path_text(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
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
    value.starts_with("\\\\") || value.starts_with("//")
}

pub fn ffmpeg_status() -> ToolStatus {
    tool_version("ffmpeg")
}

pub fn ffprobe_status() -> ToolStatus {
    tool_version("ffprobe")
}

fn tool_version(tool: &str) -> ToolStatus {
    let Some(path) = resolve_tool(tool) else {
        return ToolStatus {
            available: false,
            version: None,
        };
    };
    let output = Command::new(path)
        .arg("-version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => {
            let first_line = String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned();
            ToolStatus {
                available: true,
                version: (!first_line.is_empty()).then_some(first_line),
            }
        }
        _ => ToolStatus {
            available: false,
            version: None,
        },
    }
}

pub fn vp9_encoder_available() -> bool {
    let Some(ffmpeg) = resolve_tool("ffmpeg") else {
        return false;
    };
    let Ok(output) = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    output.status.success()
        && String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.split_whitespace().any(|token| token == "libvpx-vp9"))
}

pub fn opus_encoder_available() -> bool {
    encoder_available("libopus")
}

fn encoder_available(name: &str) -> bool {
    let Some(ffmpeg) = resolve_tool("ffmpeg") else {
        return false;
    };
    let Ok(output) = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    output.status.success()
        && String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.split_whitespace().any(|token| token == name))
}

pub fn probe(path: &Path) -> AppResult<Value> {
    let ffprobe = resolve_tool("ffprobe")
        .ok_or_else(|| AppError::io("ffprobe_unavailable", "ffprobe could not be located"))?;
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-max_alloc",
            "67108864",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            INPUT_FORMATS,
            "-show_entries",
            "format=format_name,duration,size:stream=index,codec_type,codec_name,width,height,avg_frame_rate,duration,sample_rate,channels",
            "-of",
            "json",
            "-i",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| AppError::io("ffprobe_unavailable", "ffprobe could not be started"))?;
    if !output.status.success() {
        return Err(AppError::new(
            "invalid_media",
            "ffprobe could not decode this local media file",
        ));
    }
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| AppError::io("invalid_media", "ffprobe returned invalid metadata"))?;
    Ok(value)
}

pub fn has_audio(info: &Value) -> bool {
    info.get("streams")
        .and_then(Value::as_array)
        .is_some_and(|streams| {
            streams
                .iter()
                .any(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("audio"))
        })
}

pub fn video_dimensions(info: &Value) -> AppResult<(u32, u32)> {
    let stream = info
        .get("streams")
        .and_then(Value::as_array)
        .and_then(|streams| {
            streams
                .iter()
                .find(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("video"))
        })
        .ok_or_else(|| AppError::io("video_stream_missing", "media file has no video stream"))?;
    let width = stream
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| AppError::io("invalid_media", "video dimensions are unavailable"))?;
    let height = stream
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| AppError::io("invalid_media", "video dimensions are unavailable"))?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16_777_216 {
        return Err(AppError::new(
            "unsupported_frame_size",
            "video frame dimensions exceed the 16 megapixel safety limit",
        ));
    }
    Ok((width, height))
}

pub fn validate_audio(info: &Value) -> AppResult<()> {
    if has_audio(info) {
        Ok(())
    } else {
        Err(AppError::new(
            "audio_stream_missing",
            "imported audio file has no audio stream",
        ))
    }
}

pub fn decode_png(path: &Path, time_ms: u64, output: &mut Vec<u8>) -> AppResult<()> {
    let ffmpeg = resolve_tool("ffmpeg")
        .ok_or_else(|| AppError::io("ffmpeg_unavailable", "ffmpeg could not be located"))?;
    let seek = format!("{:.3}", time_ms as f64 / 1000.0);
    let result = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-max_alloc",
            "67108864",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            INPUT_FORMATS,
            "-ss",
            &seek,
            "-i",
        ])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-an",
            "-sn",
            "-dn",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| AppError::io("ffmpeg_unavailable", "ffmpeg could not be started"))?;
    let output_data = result
        .wait_with_output()
        .map_err(|_| AppError::io("media_decode_failed", "ffmpeg frame decode failed"))?;
    if !output_data.status.success() || output_data.stdout.is_empty() {
        return Err(AppError::new(
            "frame_not_found",
            "no frame exists at the requested montage time",
        ));
    }
    output.extend_from_slice(&output_data.stdout);
    Ok(())
}

pub fn start_clip_decoder(path: &Path, start_ms: u64, frame_count: u64) -> AppResult<Child> {
    let ffmpeg = resolve_tool("ffmpeg")
        .ok_or_else(|| AppError::io("ffmpeg_unavailable", "ffmpeg could not be located"))?;
    let start = format!("{:.3}", start_ms as f64 / 1000.0);
    let frames = frame_count.to_string();
    let filter = format!("fps=30,tpad=stop_mode=clone:stop_duration=1,trim=end_frame={frames}");
    Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-max_alloc",
            "134217728",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            INPUT_FORMATS,
            "-ss",
            &start,
            "-i",
        ])
        .arg(path)
        .args([
            "-vf",
            &filter,
            "-frames:v",
            &frames,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| AppError::io("ffmpeg_unavailable", "ffmpeg could not be started"))
}

pub fn start_encoder(
    width: u32,
    height: u32,
    frame_count: u64,
    duration_ms: u64,
    audio_path: Option<&Path>,
    output_path: &Path,
    options: EncoderOptions,
) -> AppResult<Child> {
    let ffmpeg = resolve_tool("ffmpeg")
        .ok_or_else(|| AppError::io("ffmpeg_unavailable", "ffmpeg could not be located"))?;
    let video_size = format!("{width}x{height}");
    let frames = frame_count.to_string();
    let mut command = Command::new(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-threads",
        "1",
        "-max_alloc",
        "134217728",
        "-protocol_whitelist",
        "pipe",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        &video_size,
        "-framerate",
        "30",
        "-i",
        "pipe:0",
    ]);
    if let Some(audio) = audio_path {
        command
            .args([
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                INPUT_FORMATS,
                "-i",
            ])
            .arg(audio);
        let duration = format!("{:.3}", duration_ms as f64 / 1000.0);
        command.args([
            "-filter_complex",
            &format!("[1:a:0]atrim=duration={duration},asetpts=PTS-STARTPTS,apad=whole_dur={duration}[takequill_audio]"),
            "-map",
            "0:v:0",
            "-map",
            "[takequill_audio]",
            "-shortest",
        ]);
    } else {
        command.args(["-an", "-map", "0:v:0"]);
    }
    let (deadline, cpu_used) = match options.mode {
        EncodeMode::Realtime => ("realtime", "8"),
        EncodeMode::Offline => ("good", "2"),
    };
    command.args([
        "-c:v",
        "libvpx-vp9",
        "-deadline",
        deadline,
        "-cpu-used",
        cpu_used,
        "-b:v",
        "0",
        "-crf",
        "32",
        "-pix_fmt",
        "yuv420p",
        "-frames:v",
        &frames,
    ]);
    if audio_path.is_some() {
        command.args(["-c:a", "libopus", "-b:a", "128k"]);
    }
    command
        .args(["-f", "webm", "-y"])
        .arg(output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if options.isolate_console {
        isolate_from_console(&mut command);
    }
    command
        .spawn()
        .map_err(|_| AppError::io("ffmpeg_unavailable", "ffmpeg could not be started"))
}

pub fn clip_frame_counts(clips: &[(u64, u64)]) -> AppResult<Vec<u64>> {
    if clips.is_empty() || clips.len() > 1000 {
        return Err(AppError::new(
            "invalid_project",
            "project must contain 1 to 1000 clips",
        ));
    }
    let mut elapsed_ms = 0_u64;
    let mut previous_boundary = 0_u64;
    let mut counts = Vec::with_capacity(clips.len());
    for (start_ms, end_ms) in clips.iter().copied() {
        if end_ms <= start_ms {
            return Err(AppError::new(
                "invalid_project",
                "clip end must be after clip start",
            ));
        }
        elapsed_ms = elapsed_ms
            .checked_add(end_ms - start_ms)
            .ok_or_else(|| AppError::new("invalid_project", "montage duration overflows"))?;
        let boundary = u64::try_from((u128::from(elapsed_ms) * 30).div_ceil(1000))
            .map_err(|_| AppError::new("invalid_project", "render frame count overflows"))?;
        counts.push(boundary - previous_boundary);
        previous_boundary = boundary;
    }
    Ok(counts)
}

pub fn validate_rendered_output(path: &Path, with_audio: bool) -> AppResult<()> {
    let info = probe(path)?;
    let video = info
        .get("streams")
        .and_then(Value::as_array)
        .and_then(|streams| {
            streams
                .iter()
                .find(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("video"))
        })
        .ok_or_else(|| {
            AppError::io(
                "render_validation_failed",
                "rendered output has no video stream",
            )
        })?;
    if video.get("codec_name").and_then(Value::as_str) != Some("vp9") {
        return Err(AppError::new(
            "render_validation_failed",
            "rendered output is not VP9 video",
        ));
    }
    let audio_streams: Vec<_> = info
        .get("streams")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("audio"))
        .collect();
    if with_audio
        && (audio_streams
            .first()
            .and_then(|stream| stream.get("codec_name"))
            .and_then(Value::as_str)
            != Some("opus"))
    {
        return Err(AppError::new(
            "render_validation_failed",
            "rendered audio is not Opus",
        ));
    }
    if !with_audio && !audio_streams.is_empty() {
        return Err(AppError::new(
            "render_validation_failed",
            "rendered output contains an unexpected audio stream",
        ));
    }

    let ffmpeg = resolve_tool("ffmpeg")
        .ok_or_else(|| AppError::io("ffmpeg_unavailable", "ffmpeg could not be located"))?;
    let mut command = Command::new(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-xerror",
        "-nostdin",
        "-threads",
        "1",
        "-max_alloc",
        "134217728",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        "webm",
        "-i",
    ]);
    command.arg(path).args(["-map", "0:v:0"]);
    if with_audio {
        command.args(["-map", "0:a:0"]);
    }
    let status = command
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| AppError::io("ffmpeg_unavailable", "ffmpeg could not be started"))?;
    if status.success() {
        Ok(())
    } else {
        Err(AppError::new(
            "render_validation_failed",
            "rendered output did not decode completely",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsStr, fs};

    use tempfile::tempdir;

    use super::{clip_frame_counts, find_tool_in_path};

    #[test]
    fn clip_frame_counts_share_cumulative_boundaries() {
        let clips = [(0, 7), (80, 87), (0, 30), (100, 131)];
        let counts = clip_frame_counts(&clips).unwrap();
        assert_eq!(counts, [1, 0, 1, 1]);
        assert_eq!(counts.iter().sum::<u64>(), 3);
    }

    #[test]
    fn executable_lookup_skips_current_and_relative_path_entries() {
        let directory = tempdir().unwrap();
        let working = directory.path().join("working directory");
        let trusted = directory.path().join("trusted tools");
        fs::create_dir(&working).unwrap();
        fs::create_dir(&trusted).unwrap();
        let executable = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        fs::write(
            working.join(executable),
            b"untrusted current directory tool",
        )
        .unwrap();
        fs::write(trusted.join(executable), b"trusted path tool").unwrap();
        let path_value = std::env::join_paths([&working, &trusted]).unwrap();

        let resolved = find_tool_in_path("ffmpeg", &path_value, &working).unwrap();
        assert_eq!(
            resolved,
            fs::canonicalize(trusted.join(executable)).unwrap()
        );

        let relative_path = std::env::join_paths([OsStr::new("trusted tools")]).unwrap();
        assert!(find_tool_in_path("ffmpeg", &relative_path, &working).is_none());
    }
}
