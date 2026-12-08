use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use image::ImageReader;
use serde_json::Value;
use tempfile::tempdir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_takequill"))
        .args(args)
        .output()
        .expect("takequill should start")
}

fn envelope(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).expect("CLI output should be JSON")
}

fn create_video(path: &Path) {
    let output = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x48:r=30:d=1",
            "-an",
            "-c:v",
            "libvpx-vp9",
            "-lossless",
            "1",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
            "-y",
        ])
        .arg(path)
        .output()
        .expect("ffmpeg should start");
    assert!(output.status.success(), "fixture video should encode");
}

fn create_audio(path: &Path) {
    let output = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=1",
            "-c:a",
            "pcm_s16le",
            "-y",
        ])
        .arg(path)
        .output()
        .expect("ffmpeg should start");
    assert!(output.status.success(), "fixture audio should encode");
}

fn project_json(source: &str, audio: Option<&str>) -> String {
    let audio_field = audio
        .map(|path| {
            format!(
                ",\"audio\":{{\"path\":{}}}",
                serde_json::to_string(path).unwrap()
            )
        })
        .unwrap_or_default();
    format!(
        r#"{{
          "version":1,
          "source":{{"path":{}}},
          "clips":[
            {{"source_start_ms":0,"source_end_ms":7}},
            {{"source_start_ms":500,"source_end_ms":507}},
            {{"source_start_ms":0,"source_end_ms":30}},
            {{"source_start_ms":700,"source_end_ms":731}},
            {{"source_start_ms":100,"source_end_ms":400}}
          ],
          "effects":[
            {{"type":"zoom","start_ms":0,"end_ms":375,"rect":{{"x":0.25,"y":0.25,"width":0.5,"height":0.5}},"scale":2}},
            {{"type":"mask","start_ms":0,"end_ms":375,"rect":{{"x":0.4,"y":0.4,"width":0.1,"height":0.1}}}},
            {{"type":"mask","start_ms":0,"end_ms":375,"rect":{{"x":0.8,"y":0.8,"width":0.15,"height":0.15}}}},
            {{"type":"caption","start_ms":0,"end_ms":375,"text":"Ж","x":0.05,"y":0.05}}
          ]{}
        }}"#,
        serde_json::to_string(source).unwrap(),
        audio_field
    )
}

#[test]
fn render_streams_reordered_clips_composites_masks_and_handles_unicode_paths() {
    let dir = tempdir().unwrap();
    let source_name = "видео & клип.webm";
    let source = dir.path().join(source_name);
    let project = dir.path().join("монтаж план.json");
    let preview = dir.path().join("проверка preview.png");
    let rendered = dir.path().join("готовый ролик.webm");
    create_video(&source);
    fs::write(&project, project_json(source_name, None)).unwrap();

    let preview_result = run(&[
        "preview",
        project.to_str().unwrap(),
        "--at-ms",
        "0",
        "--output",
        preview.to_str().unwrap(),
        "--json",
    ]);
    let preview_json = envelope(&preview_result);
    assert_eq!(preview_result.status.code(), Some(0));
    assert_eq!(preview_json["ok"], true);
    let preview_image = ImageReader::open(&preview)
        .unwrap()
        .decode()
        .unwrap()
        .to_rgba8();
    assert_eq!(preview_image.dimensions(), (64, 48));
    assert!(
        preview_image
            .pixels()
            .any(|pixel| pixel[0] > 230 && pixel[1] > 230 && pixel[2] > 230),
        "Cyrillic caption should rasterize"
    );
    assert!(
        preview_image.get_pixel(28, 22)[0] < 12,
        "source-space privacy mask should survive zoom and resize: {:?}",
        preview_image.get_pixel(20, 20)
    );
    assert!(
        preview_image.get_pixel(58, 42)[0] < 12,
        "output-space privacy mask should be reapplied after scaling"
    );

    let render_result = run(&[
        "render",
        project.to_str().unwrap(),
        "--output",
        rendered.to_str().unwrap(),
        "--json",
    ]);
    let render_json = envelope(&render_result);
    assert_eq!(
        render_result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&render_result.stdout)
    );
    assert_eq!(render_json["ok"], true);
    assert_eq!(render_json["result"]["frame_count"], 12);
    assert_eq!(render_json["result"]["duration_ms"], 375);

    let decoded = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "webm",
            "-i",
        ])
        .arg(&rendered)
        .args([
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "pipe:1",
        ])
        .output()
        .expect("ffmpeg should start");
    assert!(decoded.status.success());
    let first_frame = image::load_from_memory_with_format(&decoded.stdout, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert!(
        first_frame.get_pixel(28, 22)[0] < 12,
        "exported frame must retain the source-space privacy mask"
    );
    assert!(
        first_frame.get_pixel(58, 42)[0] < 12,
        "exported frame must retain the output-space privacy mask"
    );

    let existing = dir.path().join("existing.webm");
    let sentinel = b"existing render must remain intact";
    fs::write(&existing, sentinel).unwrap();
    let no_clobber = run(&[
        "render",
        project.to_str().unwrap(),
        "--output",
        existing.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(envelope(&no_clobber)["error"]["code"], "output_exists");
    assert_eq!(fs::read(existing).unwrap(), sentinel);
}

#[test]
fn imported_audio_is_opus_and_stays_within_one_frame_of_video() {
    let dir = tempdir().unwrap();
    let source_name = "source clip.webm";
    let audio_name = "audio cue.wav";
    let source = dir.path().join(source_name);
    let audio = dir.path().join(audio_name);
    let project = dir.path().join("audio project.json");
    let rendered = dir.path().join("audio render.webm");
    create_video(&source);
    create_audio(&audio);
    fs::write(&project, project_json(source_name, Some(audio_name))).unwrap();

    let output = run(&[
        "render",
        project.to_str().unwrap(),
        "--output",
        rendered.to_str().unwrap(),
        "--json",
    ]);
    let value = envelope(&output);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(value["result"]["audio"], true);

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,avg_frame_rate,nb_read_frames:format=duration",
            "-count_frames",
            "-of",
            "json",
        ])
        .arg(&rendered)
        .output()
        .expect("ffprobe should start");
    assert!(probe.status.success());
    let media: Value = serde_json::from_slice(&probe.stdout).unwrap();
    let streams = media["streams"].as_array().unwrap();
    let video = streams
        .iter()
        .find(|stream| stream["codec_type"] == "video")
        .unwrap();
    let video_duration = video["nb_read_frames"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap()
        / 30.0;
    let audio_stream = streams
        .iter()
        .find(|stream| stream["codec_type"] == "audio")
        .unwrap();
    assert_eq!(audio_stream["codec_name"], "opus");
    let audio_duration = media["format"]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((video_duration - audio_duration).abs() <= 1.0 / 30.0 + 0.001);
}
