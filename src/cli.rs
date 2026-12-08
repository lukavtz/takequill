use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat};
use serde_json::{Value, json};
use tempfile::NamedTempFile;

use crate::capture;
use crate::compositor;
use crate::error::{AppError, AppResult, ErrorBody};
use crate::media;
use crate::project::{self, LoadedProject};

pub struct CliOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Default)]
struct ParsedArgs {
    positional: Vec<String>,
    options: BTreeMap<String, Option<String>>,
}

pub fn run(args: impl IntoIterator<Item = String>) -> CliOutput {
    let args: Vec<String> = args.into_iter().collect();
    let json_mode = args.iter().any(|arg| arg == "--json");
    let args: Vec<String> = args.into_iter().filter(|arg| arg != "--json").collect();
    match execute(&args) {
        Ok(result) => {
            let stdout = if json_mode {
                serde_json::to_string(&json!({"version":1,"ok":true,"result":result}))
            } else {
                serde_json::to_string_pretty(&result)
            }
            .unwrap_or_else(|_| "{}".to_owned());
            CliOutput {
                exit_code: 0,
                stdout: format!("{stdout}\n"),
                stderr: String::new(),
            }
        }
        Err(error) => {
            let stdout = if json_mode {
                serde_json::to_string(&json!({
                    "version": 1,
                    "ok": false,
                    "error": ErrorBody { code: error.code(), message: error.message().to_owned() }
                }))
                .unwrap_or_else(|_| "{}".to_owned())
                    + "\n"
            } else {
                String::new()
            };
            let stderr = if json_mode {
                String::new()
            } else {
                format!("{error}\n")
            };
            CliOutput {
                exit_code: 2,
                stdout,
                stderr,
            }
        }
    }
}

fn execute(args: &[String]) -> AppResult<Value> {
    let Some(command) = args.first().map(String::as_str) else {
        return Err(AppError::new("usage", usage()));
    };
    let parsed = parse_args(&args[1..])?;
    match command {
        "doctor" => doctor(&parsed),
        "inspect" => inspect(&parsed),
        "validate" => validate(&parsed),
        "preview" => preview(&parsed),
        "render" => render(&parsed),
        "screenshot" => screenshot(&parsed),
        "record" => record(&parsed),
        _ => Err(AppError::new("unknown_command", usage())),
    }
}

fn usage() -> &'static str {
    "usage: takequill doctor | inspect <media> | validate <project> | preview <project> --at-ms N --output PATH | render <project> --output PATH | screenshot (--window NAME | --screen [INDEX]) --output PATH | record (--window NAME | --screen [INDEX]) --duration-ms N --output PATH [--json]"
}

fn parse_args(args: &[String]) -> AppResult<ParsedArgs> {
    let mut parsed = ParsedArgs::default();
    let mut index = 0;
    while index < args.len() {
        let token = &args[index];
        if !token.starts_with("--") {
            parsed.positional.push(token.clone());
            index += 1;
            continue;
        }
        if parsed.options.contains_key(token) {
            return Err(AppError::new(
                "usage",
                "an option was supplied more than once",
            ));
        }
        if token == "--screen" {
            if args
                .get(index + 1)
                .is_some_and(|next| !next.starts_with("--"))
            {
                parsed
                    .options
                    .insert(token.clone(), Some(args[index + 1].clone()));
                index += 2;
            } else {
                parsed.options.insert(token.clone(), None);
                index += 1;
            }
            continue;
        }
        let Some(value) = args.get(index + 1) else {
            return Err(AppError::new("usage", "an option is missing its value"));
        };
        if value.starts_with("--") {
            return Err(AppError::new("usage", "an option is missing its value"));
        }
        parsed.options.insert(token.clone(), Some(value.clone()));
        index += 2;
    }
    Ok(parsed)
}

fn ensure_shape(parsed: &ParsedArgs, positional_count: usize, allowed: &[&str]) -> AppResult<()> {
    if parsed.positional.len() != positional_count
        || parsed
            .options
            .keys()
            .any(|option| !allowed.contains(&option.as_str()))
    {
        return Err(AppError::new("usage", usage()));
    }
    Ok(())
}

fn option<'a>(parsed: &'a ParsedArgs, name: &str) -> Option<&'a str> {
    parsed.options.get(name).and_then(Option::as_deref)
}

fn required_option<'a>(parsed: &'a ParsedArgs, name: &str) -> AppResult<&'a str> {
    option(parsed, name).ok_or_else(|| AppError::new("usage", format!("{name} is required")))
}

fn doctor(parsed: &ParsedArgs) -> AppResult<Value> {
    ensure_shape(parsed, 0, &[])?;
    let ffmpeg = media::ffmpeg_status();
    let ffprobe = media::ffprobe_status();
    let capture = capture::check();
    Ok(json!({
        "platform_capture": {
            "available": capture.is_ok(),
            "message": capture.err().map(|error| error.to_string())
        },
        "ffmpeg": {"available":ffmpeg.available,"version":ffmpeg.version},
        "ffprobe": {"available":ffprobe.available,"version":ffprobe.version},
        "encoders": {"vp9_libvpx":media::vp9_encoder_available(),"opus_libopus":media::opus_encoder_available()}
    }))
}

fn inspect(parsed: &ParsedArgs) -> AppResult<Value> {
    ensure_shape(parsed, 1, &[])?;
    let path = project::resolve_media_path(Path::new("."), &parsed.positional[0])?;
    media::probe(&path)
}

fn validate(parsed: &ParsedArgs) -> AppResult<Value> {
    ensure_shape(parsed, 1, &[])?;
    let loaded = project::load(Path::new(&parsed.positional[0]))?;
    let source_info = media::probe(&loaded.source_path)?;
    let (width, height) = media::video_dimensions(&source_info)?;
    let source_duration = media_duration_ms(&source_info)?;
    if loaded
        .project
        .clips
        .iter()
        .any(|clip| clip.source_end_ms > source_duration)
    {
        return Err(AppError::new(
            "clip_out_of_range",
            "a clip extends past the source media duration",
        ));
    }
    if let Some(audio_path) = &loaded.audio_path {
        let audio_info = media::probe(audio_path)?;
        media::validate_audio(&audio_info)?;
    }
    Ok(json!({
        "valid": true,
        "project_version": 1,
        "clip_count": loaded.project.clips.len(),
        "effect_count": loaded.project.effects.len(),
        "montage_duration_ms": loaded.montage_duration_ms()?,
        "source_duration_ms": source_duration,
        "source_width": width,
        "source_height": height,
        "audio": loaded.audio_path.is_some()
    }))
}

fn preview(parsed: &ParsedArgs) -> AppResult<Value> {
    ensure_shape(parsed, 1, &["--at-ms", "--output"])?;
    let at_ms = required_option(parsed, "--at-ms")?
        .parse::<u64>()
        .map_err(|_| AppError::new("usage", "--at-ms must be a non-negative integer"))?;
    let output_path = PathBuf::from(required_option(parsed, "--output")?);
    ensure_extension(&output_path, "png")?;
    ensure_not_exists(&output_path)?;

    let loaded = project::load(Path::new(&parsed.positional[0]))?;
    let source_time = loaded
        .source_time_at(at_ms)
        .ok_or_else(|| AppError::new("time_out_of_range", "preview time is outside the montage"))?;
    let info = media::probe(&loaded.source_path)?;
    let _ = media::video_dimensions(&info)?;
    let mut png_bytes = Vec::new();
    media::decode_png(&loaded.source_path, source_time, &mut png_bytes)?;
    let output = compositor::compose_png(&png_bytes, &loaded.project.effects, at_ms)?;
    let mut encoded = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(output.clone())
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(|_| AppError::io("output_encode_failed", "could not encode PNG preview"))?;
    publish_bytes(&output_path, &encoded.into_inner())?;
    Ok(json!({
        "path": output_path,
        "width": output.width(),
        "height": output.height(),
        "montage_time_ms": at_ms,
        "source_time_ms": source_time
    }))
}

fn render(parsed: &ParsedArgs) -> AppResult<Value> {
    ensure_shape(parsed, 1, &["--output"])?;
    let output_path = PathBuf::from(required_option(parsed, "--output")?);
    ensure_extension(&output_path, "webm")?;
    ensure_not_exists(&output_path)?;
    let loaded = project::load(Path::new(&parsed.positional[0]))?;
    let source_info = media::probe(&loaded.source_path)?;
    let (source_width, source_height) = media::video_dimensions(&source_info)?;
    let source_duration = media_duration_ms(&source_info)?;
    if loaded
        .project
        .clips
        .iter()
        .any(|clip| clip.source_end_ms > source_duration)
    {
        return Err(AppError::new(
            "clip_out_of_range",
            "a clip extends past the source media duration",
        ));
    }
    let (width, height) = compositor::output_dimensions(source_width, source_height)?;
    let clip_ranges: Vec<_> = loaded
        .project
        .clips
        .iter()
        .map(|clip| (clip.source_start_ms, clip.source_end_ms))
        .collect();
    let frame_counts = media::clip_frame_counts(&clip_ranges)?;
    let frame_count = frame_counts.iter().sum::<u64>();
    let montage_duration = loaded.montage_duration_ms()?;
    if let Some(audio_path) = &loaded.audio_path {
        let info = media::probe(audio_path)?;
        media::validate_audio(&info)?;
        if !media::opus_encoder_available() {
            return Err(AppError::io(
                "opus_encoder_unavailable",
                "ffmpeg has no libopus encoder",
            ));
        }
    }
    let temp_parent = output_parent(&output_path);
    let temp = NamedTempFile::new_in(temp_parent)
        .map_err(|_| AppError::io("output_write_failed", "could not create temporary output"))?;
    let mut encoder = media::start_encoder(
        width,
        height,
        frame_count,
        montage_duration,
        loaded.audio_path.as_deref(),
        temp.path(),
        media::EncoderOptions {
            mode: media::EncodeMode::Offline,
            isolate_console: false,
        },
    )?;
    let Some(mut encoder_stdin) = encoder.stdin.take() else {
        let _ = encoder.kill();
        let _ = encoder.wait();
        return Err(AppError::io(
            "ffmpeg_pipe_failed",
            "encoder input pipe was unavailable",
        ));
    };
    let output_frames = match write_project_frames(
        &loaded,
        &clip_ranges,
        &frame_counts,
        source_width,
        source_height,
        &mut encoder_stdin,
    ) {
        Ok(count) => count,
        Err(error) => {
            let _ = encoder.kill();
            let _ = encoder.wait();
            return Err(error);
        }
    };
    drop(encoder_stdin);
    let encoder_status = encoder
        .wait()
        .map_err(|_| AppError::io("media_encode_failed", "could not finish ffmpeg encoder"))?;
    if !encoder_status.success() || output_frames != frame_count {
        return Err(AppError::new(
            "media_render_failed",
            "ffmpeg could not render the complete montage",
        ));
    }
    temp.as_file()
        .sync_all()
        .map_err(|_| AppError::io("output_write_failed", "could not flush temporary output"))?;
    media::validate_rendered_output(temp.path(), loaded.audio_path.is_some())?;
    publish_temp(temp, &output_path)?;
    Ok(json!({
        "path": output_path,
        "width": width,
        "height": height,
        "frame_rate": 30,
        "frame_count": output_frames,
        "duration_ms": montage_duration,
        "audio": loaded.audio_path.is_some()
    }))
}

fn write_project_frames(
    loaded: &LoadedProject,
    clip_ranges: &[(u64, u64)],
    frame_counts: &[u64],
    source_width: u32,
    source_height: u32,
    encoder_stdin: &mut impl Write,
) -> AppResult<u64> {
    let frame_len = usize::try_from(u64::from(source_width) * u64::from(source_height) * 4)
        .map_err(|_| AppError::new("unsupported_frame_size", "source frame byte size overflows"))?;
    let mut raw = vec![0_u8; frame_len];
    let mut output_frames = 0_u64;
    for ((start_ms, _), frame_count) in clip_ranges.iter().zip(frame_counts.iter().copied()) {
        if frame_count == 0 {
            continue;
        }
        let mut decoder = media::start_clip_decoder(&loaded.source_path, *start_ms, frame_count)?;
        let Some(mut decoder_stdout) = decoder.stdout.take() else {
            let _ = decoder.kill();
            let _ = decoder.wait();
            return Err(AppError::io(
                "ffmpeg_pipe_failed",
                "decoder output pipe was unavailable",
            ));
        };
        for _ in 0..frame_count {
            if decoder_stdout.read_exact(&mut raw).is_err() {
                let _ = decoder.kill();
                let _ = decoder.wait();
                return Err(AppError::new(
                    "media_decode_failed",
                    "ffmpeg ended before all clip frames were decoded",
                ));
            }
            let montage_ms = output_frames.saturating_mul(1000) / 30;
            let composed = match compositor::compose_rgba(
                &raw,
                source_width,
                source_height,
                &loaded.project.effects,
                montage_ms,
            ) {
                Ok(composed) => composed,
                Err(error) => {
                    let _ = decoder.kill();
                    let _ = decoder.wait();
                    return Err(error);
                }
            };
            if encoder_stdin.write_all(composed.as_raw()).is_err() {
                let _ = decoder.kill();
                let _ = decoder.wait();
                return Err(AppError::io(
                    "media_encode_failed",
                    "ffmpeg could not encode a video frame",
                ));
            }
            output_frames += 1;
        }
        drop(decoder_stdout);
        let status = decoder
            .wait()
            .map_err(|_| AppError::io("media_decode_failed", "could not finish ffmpeg decoder"))?;
        if !status.success() {
            return Err(AppError::new(
                "media_decode_failed",
                "ffmpeg could not decode a clip",
            ));
        }
    }
    Ok(output_frames)
}

fn screenshot(parsed: &ParsedArgs) -> AppResult<Value> {
    let (source, output_path) = capture_options(parsed, false)?;
    ensure_extension(&output_path, "png")?;
    ensure_not_exists(&output_path)?;
    let mut stream = capture::open(&source).map_err(capture_error)?;
    let frame = stream
        .next_frame(std::time::Duration::from_secs(5))
        .map_err(capture_error)?
        .ok_or_else(|| {
            AppError::io(
                "capture_timeout",
                "capture did not return a frame within five seconds",
            )
        })?;
    let output = compositor::compose_rgba(&frame.rgba, frame.width, frame.height, &[], 0)?;
    let mut encoded = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(output.clone())
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(|_| AppError::io("output_encode_failed", "could not encode screenshot"))?;
    publish_bytes(&output_path, &encoded.into_inner())?;
    Ok(json!({"path":output_path,"width":output.width(),"height":output.height()}))
}

fn record(parsed: &ParsedArgs) -> AppResult<Value> {
    let (source, output_path) = capture_options(parsed, true)?;
    ensure_extension(&output_path, "webm")?;
    ensure_not_exists(&output_path)?;
    let duration_ms = required_option(parsed, "--duration-ms")?
        .parse::<u64>()
        .map_err(|_| AppError::new("usage", "--duration-ms must be a positive integer"))?;
    if duration_ms == 0 {
        return Err(AppError::new(
            "usage",
            "--duration-ms must be greater than zero",
        ));
    }
    if !media::vp9_encoder_available() {
        return Err(AppError::io(
            "vp9_encoder_unavailable",
            "ffmpeg has no libvpx-vp9 encoder",
        ));
    }
    let mut stream = capture::open(&source).map_err(capture_error)?;
    let first = stream
        .next_frame(std::time::Duration::from_secs(5))
        .map_err(capture_error)?
        .ok_or_else(|| {
            AppError::io(
                "capture_timeout",
                "capture did not return a frame within five seconds",
            )
        })?;
    let record_origin = Instant::now();
    let first_width = first.width;
    let first_height = first.height;
    let mut composed =
        compositor::compose_rgba_owned(first.rgba, first_width, first_height, &[], 0)?;
    let (width, height) = compositor::output_dimensions(first_width, first_height)?;
    let frame_count = u64::try_from((u128::from(duration_ms) * 30).div_ceil(1000))
        .map_err(|_| AppError::new("invalid_duration", "recording duration is too long"))?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_for_handler = stop.clone();
    ctrlc::set_handler(move || {
        stop_for_handler.store(true, std::sync::atomic::Ordering::SeqCst);
    })
    .map_err(|_| {
        AppError::io(
            "signal_handler_unavailable",
            "could not register Ctrl+C handler",
        )
    })?;
    let temp = NamedTempFile::new_in(output_parent(&output_path))
        .map_err(|_| AppError::io("output_write_failed", "could not create temporary output"))?;
    let mut encoder = media::start_encoder(
        width,
        height,
        frame_count,
        duration_ms,
        None,
        temp.path(),
        media::EncoderOptions {
            mode: media::EncodeMode::Realtime,
            isolate_console: true,
        },
    )?;
    let Some(mut encoder_stdin) = encoder.stdin.take() else {
        let _ = encoder.kill();
        let _ = encoder.wait();
        return Err(AppError::io(
            "ffmpeg_pipe_failed",
            "encoder input pipe was unavailable",
        ));
    };

    let mut output_frames = 0_u64;
    let mut source_frames = 1_u64;
    let mut stop_reason = "duration_reached";
    while output_frames < frame_count {
        if stop.load(std::sync::atomic::Ordering::SeqCst) {
            stop_reason = "user_stopped";
            break;
        }
        if output_frames > 0 && Instant::now() >= record_origin + Duration::from_millis(duration_ms)
        {
            stop_reason = "duration_reached";
            break;
        }
        if encoder_stdin.write_all(composed.as_raw()).is_err() {
            let _ = encoder.kill();
            let _ = encoder.wait();
            return Err(AppError::io(
                "media_encode_failed",
                "ffmpeg could not encode a captured frame",
            ));
        }
        output_frames += 1;
        if output_frames == 1 {
            eprintln!("record_ready source_frames={source_frames} encoded_frames={output_frames}");
        } else if output_frames.is_multiple_of(300) {
            eprintln!(
                "record_progress source_frames={source_frames} encoded_frames={output_frames}"
            );
        }
        if Instant::now() >= record_origin + Duration::from_millis(duration_ms) {
            stop_reason = "duration_reached";
            break;
        }
        if output_frames >= frame_count {
            break;
        }
        let deadline =
            record_origin + Duration::from_nanos(output_frames.saturating_mul(1_000_000_000) / 30);
        let mut polled = false;
        loop {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                stop_reason = "user_stopped";
                break;
            }
            let now = Instant::now();
            if polled && now >= deadline {
                break;
            }
            match stream.next_frame(deadline.saturating_duration_since(now)) {
                Ok(Some(next)) => {
                    polled = true;
                    if next.width != first_width || next.height != first_height {
                        stop_reason = "source_resized";
                        break;
                    }
                    composed = match compositor::compose_rgba_owned(
                        next.rgba,
                        first_width,
                        first_height,
                        &[],
                        output_frames.saturating_mul(1000) / 30,
                    ) {
                        Ok(composed) => composed,
                        Err(error) => {
                            let _ = encoder.kill();
                            let _ = encoder.wait();
                            return Err(error);
                        }
                    };
                    source_frames += 1;
                }
                Ok(None) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if !remaining.is_zero() {
                        thread::sleep(remaining);
                    }
                    break;
                }
                Err(capture::CaptureError::Closed) => {
                    stop_reason = "source_closed";
                    break;
                }
                Err(capture::CaptureError::Resized) => {
                    stop_reason = "source_resized";
                    break;
                }
                Err(error) => {
                    let _ = encoder.kill();
                    let _ = encoder.wait();
                    return Err(capture_error(error));
                }
            }
            if polled && Instant::now() >= deadline {
                break;
            }
        }
        if matches!(
            stop_reason,
            "user_stopped" | "source_closed" | "source_resized"
        ) {
            break;
        }
    }
    let capture_elapsed_ms = u64::try_from(record_origin.elapsed().as_millis()).unwrap_or(u64::MAX);
    drop(encoder_stdin);
    let encoder_status = encoder
        .wait()
        .map_err(|_| AppError::io("media_encode_failed", "could not finish ffmpeg encoder"))?;
    if !encoder_status.success() || output_frames == 0 {
        return Err(AppError::new(
            "media_encode_failed",
            "ffmpeg could not finalize the recording",
        ));
    }
    let actual_duration_ms = output_frames.saturating_mul(1000) / 30;
    let elapsed_ms = u64::try_from(record_origin.elapsed().as_millis()).unwrap_or(u64::MAX);
    let duration_overrun_ms = elapsed_ms.saturating_sub(duration_ms);
    let capture_overrun_ms = capture_elapsed_ms.saturating_sub(duration_ms);
    temp.as_file()
        .sync_all()
        .map_err(|_| AppError::io("output_write_failed", "could not flush temporary output"))?;
    media::validate_rendered_output(temp.path(), false)?;
    publish_temp(temp, &output_path)?;
    Ok(json!({
        "path":output_path,
        "width":width,
        "height":height,
        "frames":output_frames,
        "source_frames":source_frames,
        "duration_ms":actual_duration_ms,
        "requested_duration_ms":duration_ms,
        "capture_elapsed_ms":capture_elapsed_ms,
        "elapsed_ms":elapsed_ms,
        "duration_overrun_ms":duration_overrun_ms,
        "capture_overrun_ms":capture_overrun_ms,
        "stop_reason":stop_reason
    }))
}

fn capture_options(parsed: &ParsedArgs, recording: bool) -> AppResult<(capture::Source, PathBuf)> {
    let allowed = if recording {
        &["--window", "--screen", "--output", "--duration-ms"][..]
    } else {
        &["--window", "--screen", "--output"][..]
    };
    ensure_shape(parsed, 0, allowed)?;
    let output = PathBuf::from(required_option(parsed, "--output")?);
    let window = option(parsed, "--window");
    let screen = parsed.options.get("--screen");
    let source = match (window, screen) {
        (Some(name), None) => capture::Source::Window(name.to_owned()),
        (None, Some(index)) => capture::Source::Screen(
            index
                .as_deref()
                .map(str::parse::<u32>)
                .transpose()
                .map_err(|_| {
                    AppError::new("usage", "--screen index must be a non-negative integer")
                })?,
        ),
        _ => {
            return Err(AppError::new(
                "usage",
                "choose exactly one of --window or --screen",
            ));
        }
    };
    Ok((source, output))
}

fn capture_error(error: capture::CaptureError) -> AppError {
    match error {
        capture::CaptureError::Closed => {
            AppError::io("capture_source_closed", "capture source is closed")
        }
        capture::CaptureError::Resized => {
            AppError::io("capture_source_resized", "capture source changed size")
        }
        capture::CaptureError::Permission(message) => {
            AppError::new("capture_permission_denied", message)
        }
        capture::CaptureError::Unavailable(message) => {
            AppError::new("capture_unavailable", message)
        }
        capture::CaptureError::Failed(message) => AppError::new("capture_failed", message),
    }
}

fn media_duration_ms(info: &Value) -> AppResult<u64> {
    let duration = info
        .pointer("/format/duration")
        .and_then(Value::as_str)
        .or_else(|| {
            info.get("streams")
                .and_then(Value::as_array)?
                .iter()
                .find(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("video"))?
                .get("duration")?
                .as_str()
        })
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| {
            AppError::io(
                "media_duration_unknown",
                "media duration could not be determined",
            )
        })?;
    Ok((duration * 1000.0).ceil() as u64)
}

fn ensure_extension(path: &Path, extension: &str) -> AppResult<()> {
    if path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
    {
        Ok(())
    } else {
        Err(AppError::new(
            "unsupported_output_format",
            format!("output file must use .{extension}"),
        ))
    }
}

fn ensure_not_exists(path: &Path) -> AppResult<()> {
    if fs::symlink_metadata(path).is_ok() {
        Err(AppError::new("output_exists", "output file already exists"))
    } else {
        Ok(())
    }
}

fn output_parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn publish_bytes(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let mut temp = NamedTempFile::new_in(output_parent(path))
        .map_err(|_| AppError::io("output_write_failed", "could not create temporary output"))?;
    temp.write_all(bytes)
        .map_err(|_| AppError::io("output_write_failed", "could not write temporary output"))?;
    temp.as_file()
        .sync_all()
        .map_err(|_| AppError::io("output_write_failed", "could not flush temporary output"))?;
    publish_temp(temp, path)
}

fn publish_temp(temp: NamedTempFile, path: &Path) -> AppResult<()> {
    temp.persist_noclobber(path).map(|_| ()).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            AppError::new("output_exists", "output file already exists")
        } else {
            AppError::io("output_publish_failed", "could not publish output file")
        }
    })
}
