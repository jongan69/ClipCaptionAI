//! Bounded private selection preview via local FFmpeg and FFplay.
//! The player owns its real A/V clock; this is not a fake embedded playhead.
mod stream;
use crate::{
    analysis, media,
    project::{Project, MAX_CLIP_MS},
};
use std::{
    collections::VecDeque,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackRange {
    pub start_ms: u64,
    pub end_ms: u64,
    pub position_ms: u64,
}
impl PlaybackRange {
    pub fn new(
        start_ms: u64,
        end_ms: u64,
        position_ms: u64,
        duration_ms: u64,
    ) -> Result<Self, String> {
        if start_ms >= end_ms || end_ms > duration_ms || end_ms - start_ms > MAX_CLIP_MS {
            return Err("Choose a source range of up to three minutes.".into());
        }
        if position_ms < start_ms || position_ms >= end_ms {
            return Err("Choose a playhead inside the selected range.".into());
        }
        Ok(Self {
            start_ms,
            end_ms,
            position_ms,
        })
    }
    // FFplay -ss can decode and present the preceding keyframe. A cursor
    // request is its own bounded excerpt in both playback modes.
    fn tail(self) -> Self {
        Self { start_ms: self.position_ms, ..self }
    }
}
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}
fn stopped(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("Playback cancelled.".into())
    } else {
        Ok(())
    }
}
struct Preview {
    _temp: tempfile::TempDir,
    path: PathBuf,
}
impl Preview {
    fn new() -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| format!("Create private playback preview: {e}"))?;
        let path = temp.path().join("selection.mp4");
        Ok(Self { _temp: temp, path })
    }
}

// Only finished, validated media belongs here. No disk cache or persistent index.
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 8;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Frame(u64),
    Excerpt(u64, u64),
}
#[derive(Default)]
struct Recent(VecDeque<(Key, Arc<[u8]>)>);
impl Recent {
    fn get(&mut self, key: Key) -> Option<Arc<[u8]>> {
        let pos = self.0.iter().position(|(k, _)| *k == key)?;
        let entry = self.0.remove(pos)?;
        let bytes = entry.1.clone();
        self.0.push_front(entry);
        Some(bytes)
    }

    fn insert(&mut self, key: Key, bytes: Vec<u8>) {
        self.insert_bounded(key, bytes, MAX_BYTES);
    }

    fn insert_bounded(&mut self, key: Key, bytes: Vec<u8>, limit: usize) {
        if bytes.is_empty() || bytes.len() > limit {
            return;
        }
        self.0.retain(|(k, _)| *k != key);
        while self.0.len() >= MAX_ENTRIES
            || self.0.iter().map(|(_, b)| b.len()).sum::<usize>() + bytes.len() > limit
        {
            self.0.pop_back();
        }
        self.0.push_front((key, bytes.into()));
    }
}

/// One open recording. Cloned worker handles share only this session's media.
pub struct ReviewSession {
    source: PathBuf,
    sha256: String,
    duration_ms: u64,
    recent: Mutex<Recent>,
}
impl std::fmt::Debug for ReviewSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReviewSession").field("duration_ms", &self.duration_ms).finish_non_exhaustive()
    }
}

impl ReviewSession {
    pub fn open(project: &Project) -> Result<Arc<Self>, String> {
        if !analysis::is_local_path(&project.source) {
            return Err("Playback requires a local source file.".into());
        }
        project.verify_preview_source()?;
        let info = media::probe(&project.source)?;
        project.verify_preview_source()?;
        Ok(Arc::new(Self {
            source: project.source.clone(),
            sha256: project.source_sha256.clone(),
            duration_ms: info.duration_ms,
            recent: Mutex::default(),
        }))
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    fn verify(&self, project: &Project) -> Result<(), String> {
        if self.source != project.source || self.sha256 != project.source_sha256 {
            return Err("Reopen the correct recording before preview.".into());
        }
        project.verify_preview_source()
    }

    pub fn frame(&self, project: &Project, at: u64) -> Result<Vec<u8>, String> {
        self.frame_controlled(project, at, &AtomicBool::new(false))
    }

    pub fn frame_controlled(
        &self, project: &Project, at: u64, stop: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        stopped(stop)?;
        self.verify(project)?;
        if at >= self.duration_ms {
            return Err("Preview time is outside the recording.".into());
        }
        let key = Key::Frame(at);
        let cached = self.recent.lock().ok().and_then(|mut c| c.get(key));
        let frame = match &cached {
            Some(bytes) => bytes.to_vec(),
            None => media::preview_controlled(&self.source, at, stop)?,
        };
        self.verify(project)?;
        stopped(stop)?;
        if cached.is_none() {
            if let Ok(mut c) = self.recent.lock() {
                c.insert(key, frame.clone());
            }
        }
        Ok(frame)
    }

    #[cfg(test)]
    fn prepare(
        &self,
        project: &Project,
        range: PlaybackRange,
        stop: &AtomicBool,
    ) -> Result<Preview, String> {
        self.prepare_seekable(project, range, stop, &mut |_| {})
    }

    fn prepare_seekable(
        &self, project: &Project, range: PlaybackRange, stop: &AtomicBool,
        report: &mut dyn FnMut(String),
    ) -> Result<Preview, String> {
        stopped(stop)?;
        self.verify(project)?;
        PlaybackRange::new(range.start_ms, range.end_ms, range.position_ms, self.duration_ms)?;
        // Callers choose the excerpt start. Gain is applied only by FFplay.
        let key = Key::Excerpt(range.start_ms, range.end_ms);
        let preview = Preview::new()?;
        let cached = self.recent.lock().ok().and_then(|mut c| c.get(key));
        if let Some(bytes) = cached {
            report("Restoring a verified preview…".into());
            std::fs::File::create_new(&preview.path)
                .and_then(|mut file| file.write_all(&bytes))
                .map_err(|e| format!("Restore private playback preview: {e}"))?;
        } else {
            render(&self.source, range, &preview.path, stop, report)?;
            self.cache_excerpt(project, key, &preview.path, stop)?;
        }
        stopped(stop)?;
        self.verify(project)?;
        Ok(preview)
    }

    fn cache_excerpt(
        &self, project: &Project, key: Key, path: &Path, stop: &AtomicBool,
    ) -> Result<(), String> {
        stopped(stop)?;
        self.verify(project)?;
        if std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_BYTES as u64) {
            if let Ok(bytes) = std::fs::read(path) {
                stopped(stop)?;
                self.verify(project)?;
                if let Ok(mut c) = self.recent.lock() {
                    c.insert(key, bytes);
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn render_proxy(
    source: &Path, range: PlaybackRange, path: &Path, stop: &AtomicBool,
) -> Result<(), String> {
    render(source, range, path, stop, &mut |_| {})
}

fn encoder(source: &Path, range: PlaybackRange) -> Result<Command, String> {
    let mut ffmpeg = crate::media_tools::command("ffmpeg");
    ffmpeg
        // Keep source cadence for motion review. Only the disposable player
        // copy uses the cheaper scaler and a bounded filter thread pool.
        .args(["-hide_banner", "-v", "error", "-nostdin", "-n", "-filter_threads", "2"])
        .args(media::LOCAL_INPUT)
        .args(["-ss", &seconds(range.start_ms), "-i"])
        .arg(media::source_path(source)?)
        .args([
            "-t",
            &seconds(range.end_ms - range.start_ms),
            "-map",
            "0:V:0",
            "-map",
            "0:a:0?",
            "-sn",
            "-dn",
            "-map_metadata", "-1",
            "-map_chapters", "-1",
            "-vf",
            "scale=640:640:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=fast_bilinear,setsar=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "24",
            "-threads",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
        ]);
    Ok(ffmpeg)
}

fn render(
    source: &Path, range: PlaybackRange, path: &Path, stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    let mut ffmpeg = encoder(source, range)?;
    ffmpeg.args(["-movflags", "+faststart", "-nostats", "-progress", "pipe:1"]).arg(path);
    let duration = range.end_ms - range.start_ms;
    let began = Instant::now();
    report("Preparing seekable preview…".into());
    media::process::capture(
        &mut ffmpeg, "ffmpeg", stop, Duration::from_secs(300),
        Some(&mut |ms| report(format!("Preparing preview · {}",
            media::process::progress_text(ms, duration, began.elapsed())))),
    )?;
    report("Verifying preview timing and tracks…".into());
    check_file(path, duration, stop)
}

fn check_file(path: &Path, duration: u64, stop: &AtomicBool) -> Result<(), String> {
    stopped(stop)?;
    let checked_path = media::source_path(path)?;
    let metadata = media::process::capture(
        crate::media_tools::command("ffprobe")
            .args(["-v", "error"])
            .args(media::LOCAL_INPUT)
            .args([
                "-show_entries",
                "format=duration:stream=codec_type,start_time,duration,width,height:stream_disposition=attached_pic",
                "-of",
                "json",
                "-i",
            ])
            .arg(&checked_path),
        "ffprobe", stop, Duration::from_secs(15), None,
    )?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&metadata).map_err(|e| e.to_string())?;
    validate_preview(&metadata, duration)
}

fn validate_preview(metadata: &serde_json::Value, expected: u64) -> Result<(), String> {
    let parse = |value: &serde_json::Value| {
        value
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    // Allow final frame/codec rounding, never substantive overshoot.
    let seconds_expected = expected as f64 / 1000.0;
    if !parse(&metadata["format"]["duration"]).is_some_and(|d| (d - seconds_expected).abs() <= 0.15)
    {
        return Err("Private preview container duration does not match range.".into());
    }
    let streams = metadata["streams"]
        .as_array()
        .ok_or("Missing private playback streams.")?;
    let mut video = 0;
    let mut audio = 0;
    for stream in streams {
        match stream["codec_type"].as_str() {
            Some("video") => {
                if !["width", "height"].iter().all(|&key| matches!(stream[key].as_u64(), Some(1..=640)))
                    || stream["disposition"]["attached_pic"].as_u64() != Some(0)
                    || !parse(&stream["duration"]).is_some_and(|d| (d - seconds_expected).abs() <= 0.15)
                {
                    return Err("Private preview did not match the requested range.".into());
                }
                video += 1;
            }
            Some("audio") => audio += 1,
            _ => return Err("Unexpected private playback stream.".into()),
        }
        let start = parse(&stream["start_time"]).ok_or("Missing playback stream start.")?;
        let duration = parse(&stream["duration"]).ok_or("Missing playback stream duration.")?;
        if start < -0.15 || duration <= 0.0 || start + duration > seconds_expected + 0.15 {
            return Err("Private playback stream exceeds the selected range.".into());
        }
    }
    if video != 1 || audio > 1 {
        return Err("Unexpected private playback track count.".into());
    }
    Ok(())
}
// +18 dB before the lookahead limiter, with ~2 dB of sample headroom.
// Disable automatic makeup gain and compensate for the lookahead delay.
const BOOST_FILTER: &str =
    "alimiter=level_in=7.943282:limit=0.79:attack=5:release=80:level=false:latency=true";

// Independent of Boost. Reduce rumble and a recurrent low tone, soften high
// clatter, then reduce level swings. The limiter compensates its own delay.
const SPEECH_FILTER: &str = concat!(
    "highpass=f=120:precision=f64,",
    "equalizer=f=188:t=q:w=9:g=-7:precision=f64,",
    "lowpass=f=6000:precision=f64,",
    "equalizer=f=2200:t=q:w=0.85:g=3:precision=f64,",
    "acompressor=threshold=0.01:ratio=3.5:attack=6:release=180:makeup=20:knee=3:link=maximum,",
    "alimiter=limit=0.65:attack=5:release=80:level=false:latency=true",
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewAudio {
    #[default]
    Original,
    Boost,
    Speech,
}

impl std::fmt::Display for PreviewAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Original => "Original",
            Self::Boost => "Boost +18 dB",
            Self::Speech => "Speech focus",
        })
    }
}

fn player(audio: PreviewAudio, seekable: bool) -> Command {
    let mut command = crate::media_tools::command("ffplay");
    match audio {
        PreviewAudio::Original => {}
        PreviewAudio::Boost => { command.args(["-af", BOOST_FILTER]); }
        PreviewAudio::Speech => { command.args(["-af", SPEECH_FILTER]); }
    }
    let keys = if seekable { "Space pause, arrows seek, Esc close" } else { "Space pause, Esc close" };
    let title = format!("ClipCaptionAI - {audio} ({keys})");
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-autoexit",
            "-sync",
            "audio",
            "-seek_interval",
            "1",
            "-window_title",
            &title,
        ]);
    command
}

fn command(path: &Path, audio: PreviewAudio) -> Command {
    let mut command = player(audio, true);
    command
        .args(media::LOCAL_INPUT)
        .arg("-i")
        .arg(path);
    command
}
/// User-initiated playback in a separate local player window. Space pauses,
/// arrows and mouse seek within the ephemeral excerpt, Escape closes it.
/// The parent app can cancel the child and clean the excerpt at any time.
pub fn play(project: &Project, range: PlaybackRange, stop: &AtomicBool) -> Result<(), String> {
    play_with_boost(project, range, stop, false)
}

/// Apply optional gain only in the player, after decoding the private excerpt.
pub fn play_with_boost(
    project: &Project,
    range: PlaybackRange,
    stop: &AtomicBool,
    boost: bool,
) -> Result<(), String> {
    let audio = if boost { PreviewAudio::Boost } else { PreviewAudio::Original };
    play_with_audio(project, range, stop, audio)
}

pub fn play_with_audio(
    project: &Project,
    range: PlaybackRange,
    stop: &AtomicBool,
    audio: PreviewAudio,
) -> Result<(), String> {
    stopped(stop)?;
    ReviewSession::open(project)?.play(project, range, stop, audio)
}

impl ReviewSession {
    pub fn play(
        &self,
        project: &Project,
        range: PlaybackRange,
        stop: &AtomicBool,
        audio: PreviewAudio,
    ) -> Result<(), String> {
        self.play_controlled(project, range, stop, audio, true, &mut |_| {})
    }

    /// Linear play pipes only the requested interval to FFplay. Seekable play
    /// uses a checked, bounded MP4. Neither player receives the original path.
    pub fn play_controlled(
        &self,
        project: &Project,
        range: PlaybackRange,
        stop: &AtomicBool,
        audio: PreviewAudio,
        seekable: bool,
        report: &mut dyn FnMut(String),
    ) -> Result<(), String> {
        stopped(stop)?;
        self.verify(project)?;
        PlaybackRange::new(range.start_ms, range.end_ms, range.position_ms, self.duration_ms)?;
        // Validate the whole selection first. Cache and seek only within
        // the requested tail so an earlier full-range replay cannot leak in.
        let range = range.tail();
        let key = Key::Excerpt(range.start_ms, range.end_ms);
        let hit = self.recent.lock().ok().is_some_and(|mut c| c.get(key).is_some());
        if seekable || hit {
            let preview = self.prepare_seekable(project, range, stop, report)?;
            report("Seekable player · Space pauses, arrows seek, Esc closes".into());
            media::process::capture(
                &mut command(&preview.path, audio),
                "ffplay", stop, Duration::from_secs(1800), None,
            )?;
        } else {
            let duration = range.end_ms - range.start_ms;
            let preview = Preview::new()?;
            let mut ffmpeg = encoder(&self.source, range)?;
            ffmpeg.current_dir(preview.path.parent().ok_or("Missing private preview folder.")?);
            report("Starting linear preview · Space pauses, Esc closes".into());
            if stream::play(ffmpeg, player(audio, false), stop, report, duration)? {
                check_file(&preview.path, duration, stop)?;
                self.cache_excerpt(project, key, &preview.path, stop)?;
            }
        }
        stopped(stop)?;
        self.verify(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    #[test]
    fn recent_media_limits_bytes_and_evicts_least_recently_used() {
        let mut cache = Recent::default();
        for at in 0..MAX_ENTRIES as u64 {
            cache.insert(Key::Frame(at), vec![at as u8]);
        }
        assert!(cache.get(Key::Frame(0)).is_some());
        cache.insert(Key::Excerpt(0, 1), vec![1]);
        assert!(cache.get(Key::Frame(1)).is_none());
        assert!(cache.get(Key::Frame(0)).is_some());
        cache.insert_bounded(Key::Frame(0), vec![2; 3], 4);
        assert_eq!(cache.0.len(), 2);
        cache.insert_bounded(Key::Frame(4), vec![3; 5], 4);
        cache.insert(Key::Frame(5), vec![]);
        assert_eq!(cache.0.len(), 2);
        assert_eq!(&*cache.get(Key::Frame(0)).unwrap(), &[2; 3]);
        assert_eq!(&*cache.get(Key::Excerpt(0, 1)).unwrap(), &[1]);
    }

    #[test]
    fn combined_probe_rejects_bad_geometry_timing_and_tracks() {
        use serde_json::json;
        let valid = json!({
            "format": {"duration": "17.200"},
            "streams": [
                {"codec_type":"video", "width":640, "height":360, "start_time":"0.016667",
                 "duration":"17.183333","disposition":{"attached_pic":0}},
                {"codec_type":"audio","start_time":"0.000","duration":"17.200"}
            ]
        });
        validate_preview(&valid, 17_200).unwrap();
        for (path,value) in [
            ("/streams/0/width",json!(641)), ("/streams/0/height",json!(0)),
            ("/streams/0/disposition/attached_pic",json!(1)),
            ("/streams/0/duration",json!("16.2")), ("/streams/1/duration",json!("17.4")),
            ("/streams/1/start_time",json!("-0.2")), ("/format/duration",json!("NaN")),
            ("/streams/1/codec_type",json!("subtitle")),
        ] {
            let mut bad = valid.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(validate_preview(&bad, 17_200).is_err(), "{path}");
        }
        let mut silent = valid;
        silent["streams"].as_array_mut().unwrap().pop();
        validate_preview(&silent, 17_200).unwrap();
    }
    #[test]
    fn range_and_position_are_bounded() {
        assert!(PlaybackRange::new(100, 200, 200, 500).is_err());
        assert!(PlaybackRange::new(100, 200, 99, 500).is_err());
        assert!(PlaybackRange::new(0, 501, 0, 500).is_err());
        assert!(PlaybackRange::new(10, 10, 10, 100).is_err());
        let cursor = PlaybackRange::new(100, 200, 150, 500).unwrap();
        assert_eq!(cursor.tail(), PlaybackRange::new(150, 200, 150, 500).unwrap());
        assert_eq!(cursor.tail().tail(), cursor.tail());
        let player = command(Path::new("private.mp4"), PreviewAudio::Original);
        assert!(!player.get_args().any(|arg| arg == "-ss"));
    }
    #[test]
    fn playback_gain_lifts_quiet_audio_limits_loud_peaks_and_preserves_clock() {
        let decode = |filter: &str| {
            let out = crate::media_tools::command("ffmpeg")
                .args([
                    "-v", "error", "-nostdin", "-f", "lavfi", "-i",
                    "aevalsrc=if(between(t\\,0.1\\,0.2)\\,0.01\\,if(between(t\\,0.5\\,0.7)\\,0.8\\,0))*sin(2*PI*1000*t):s=48000:d=1",
                    "-af", filter, "-f", "f32le", "-",
                ])
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            out.stdout.chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        let original = decode("anull");
        let boosted = decode(BOOST_FILTER);
        assert_eq!(boosted.len(), original.len());
        let onset = |samples: &[f32]| samples.iter().position(|v| v.abs() > 0.0001).unwrap();
        assert!(onset(&boosted).abs_diff(onset(&original)) <= 1);
        let peak = |samples: &[f32]| samples.iter().map(|v| v.abs()).fold(0.0, f32::max);
        assert!((7.93..7.96).contains(&(peak(&boosted[..12000]) / peak(&original[..12000]))));
        assert!((0.78..=0.791).contains(&peak(&boosted)));
        assert!(boosted[40000..].iter().all(|&v| v == 0.0));
    }

    #[test]
    fn speech_filter_preserves_sample_clock_and_reduces_level_swings() {
        for rate in [44_100, 48_000] {
            let fixture = format!(
                "aevalsrc=if(between(t\\,0.1\\,0.3)\\,0.002\\,if(between(t\\,0.5\\,0.7)\\,0.9\\,0))*sin(2*PI*1000*t):s={rate}:d=1"
            );
            let decode = |filter: &str| {
                let out = crate::media_tools::command("ffmpeg")
                    .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", &fixture,
                           "-af", filter, "-f", "f32le", "-"])
                    .output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                out.stdout.chunks_exact(4)
                    .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                    .collect::<Vec<_>>()
            };
            let a = decode(BOOST_FILTER);
            let b = decode(SPEECH_FILTER);
            assert_eq!((a.len(), b.len()), (rate, rate));
            let peak = |x: &[f32]| x.iter().map(|v| v.abs()).fold(0.0, f32::max);
            let onset = |x: &[f32]| x.iter().position(|v| v.abs() > 0.0001).unwrap();
            assert!(onset(&a).abs_diff(onset(&b)) <= 2);
            assert!(onset(&a[rate*4/10..]).abs_diff(onset(&b[rate*4/10..])) <= 2);
            assert!(b.iter().all(|v| v.is_finite()));
            assert!(peak(&b) <= 0.651 && peak(&b) < peak(&a));
            assert!(peak(&b[..rate/3]) > 2.0 * peak(&a[..rate/3]));
            assert!(peak(&b[rate*9/10..]) < 1e-6);
        }
    }

    #[test]
    fn actual_bounded_excerpt_video_audio_and_dummy_player() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fixture.mp4");
        let status = crate::media_tools::command("ffmpeg")
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x90:r=25:d=4",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=if(between(t\\,1.5\\,1.7)\\,0.2*sin(2*PI*1000*t)\\,0):s=48000:d=4",
                "-vf",
                "drawbox=color=white:t=fill:enable='between(t,1.5,1.7)'",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-threads",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let project = Project::new(&source, Vec::new()).unwrap();
        let stop = AtomicBool::new(false);
        let range = PlaybackRange::new(1000, 2500, 1000, 4000).unwrap();
        let session = ReviewSession::open(&project).unwrap();
        let preview = session.prepare(&project, range, &stop).unwrap();
        let original_path = preview.path.clone();
        let original = std::fs::read(&original_path).unwrap();
        drop(preview);
        assert!(!original_path.exists());
        let cached = |key| session.recent.lock().unwrap().get(key);
        let key = Key::Excerpt(1000, 2500);
        let bytes = cached(key).unwrap();
        let offset_range = PlaybackRange::new(1000, 2500, 1250, 4000).unwrap();
        let preview = session.prepare(&project, offset_range, &stop).unwrap();
        assert!(Arc::ptr_eq(&bytes, &cached(key).unwrap()));
        assert_eq!(std::fs::read(&preview.path).unwrap(), original);
        assert!(cached(Key::Excerpt(1001, 2500)).is_none());
        assert!(cached(Key::Excerpt(1000, 2501)).is_none());
        for bad in [
            PlaybackRange { position_ms: 2500, ..range },
            PlaybackRange { end_ms: 4001, ..range },
        ] {
            assert!(session.prepare(&project, bad, &stop).is_err());
        }
        let still = session.frame(&project, 1000).unwrap();
        let frame = cached(Key::Frame(1000)).unwrap();
        assert_eq!(session.frame(&project, 1000).unwrap(), still);
        assert!(Arc::ptr_eq(&frame, &cached(Key::Frame(1000)).unwrap()));
        assert_ne!(session.frame(&project, 1600).unwrap(), still);
        assert!(session.frame(&project, 4000).is_err());
        assert!(ReviewSession::open(&project).unwrap().recent.lock().unwrap().0.is_empty());
        let path = preview.path.clone();
        let probes = crate::media_tools::command("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,start_time,duration",
                "-of",
                "json",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(probes.status.success());
        let json: serde_json::Value = serde_json::from_slice(&probes.stdout).unwrap();
        let streams = json["streams"].as_array().unwrap();
        assert_eq!(streams.len(), 2);
        for stream in streams {
            let start = stream["start_time"]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap();
            let length = stream["duration"].as_str().unwrap().parse::<f64>().unwrap();
            assert!(start.abs() < 0.05);
            assert!((length - 1.5).abs() < 0.10);
        }
        // Decode the actual clipped audio pulse and video flash, independently.
        let decoded = crate::media_tools::command("ffmpeg")
            .args(["-hide_banner", "-v", "info", "-i"])
            .arg(&path)
            .args([
                "-vf",
                "signalstats,metadata=print:key=lavfi.signalstats.YAVG",
                "-af",
                "silencedetect=n=-35dB:d=0.05",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        let log = String::from_utf8_lossy(&decoded.stderr);
        let mut current_pts = None;
        let mut flash = None;
        let mut audio = None;
        for l in log.lines() {
            if let Some((_, suffix)) = l.split_once("pts_time:") {
                current_pts = suffix
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<f64>().ok());
            }
            if let Some((_, avg)) = l.split_once("lavfi.signalstats.YAVG=") {
                if avg.trim().parse::<f64>().is_ok_and(|v| v > 150.0) && flash.is_none() {
                    flash = current_pts;
                }
            }
            if let Some((_, value)) = l.split_once("silence_end: ") {
                if audio.is_none() {
                    audio = value
                        .split_whitespace()
                        .next()
                        .and_then(|x| x.parse::<f64>().ok());
                }
            }
        }
        let (flash, audio) = (flash.unwrap(), audio.unwrap());
        assert!((flash - 0.5).abs() < 0.065, "flash {flash}");
        assert!((audio - 0.5).abs() < 0.065, "audio {audio}");
        assert!((flash - audio).abs() < 0.065);
        println!(
            "Actual excerpt pulse: video {:.3}s, audio {:.3}s, difference {:.3}s",
            flash,
            audio,
            (flash - audio).abs()
        );
        for (mode, filter) in [
            (PreviewAudio::Original, None),
            (PreviewAudio::Boost, Some(BOOST_FILTER)),
            (PreviewAudio::Speech, Some(SPEECH_FILTER)),
        ] {
            let mut player = command(&path, mode);
            let args: Vec<_> = player.get_args().collect();
            assert!(!args.contains(&std::ffi::OsStr::new("-ss")));
            assert!(args.windows(2).any(|pair| pair[0] == "-sync" && pair[1] == "audio"));
            let filters: Vec<_> = args.windows(2)
                .filter(|pair| pair[0] == "-af")
                .map(|pair| pair[1].to_str().unwrap())
                .collect();
            assert_eq!(filters, filter.into_iter().collect::<Vec<_>>());
            player
                .env("SDL_VIDEODRIVER", "dummy")
                .env("SDL_AUDIODRIVER", "dummy");
            let (_, err) = analysis::bounded_capture(&mut player, Duration::from_secs(15), &stop).unwrap();
            // FFplay can emit a terminal line-clear on normal exit.
            let errors = String::from_utf8_lossy(&err).replace("\x1b[2K", "");
            assert!(errors.trim().is_empty(), "{mode}: {errors}");
        }
        // Stop a second actual local player during playback. The shared bounded
        // child runner kills and reaps the child before returning.
        let cancel = AtomicBool::new(false);
        let mut child = command(&path, PreviewAudio::Speech);
        child
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                cancel.store(true, Ordering::Relaxed);
            });
            assert!(
                analysis::bounded_capture(&mut child, Duration::from_secs(15), &cancel).is_err()
            );
        });
        drop(preview);
        assert!(!path.exists());
        project.verify_source().unwrap();
        stop.store(true, Ordering::Relaxed);
        assert!(session.prepare(&project, range, &stop).is_err());
        stop.store(false, Ordering::Relaxed);
        let reject = |p: &Project| {
            assert!(session.prepare(p, range, &stop).is_err());
            assert!(session.frame(p, 1000).is_err());
        };
        let mut wrong = project.clone();
        wrong.source_sha256 = "0".repeat(64);
        reject(&wrong);
        let other = tmp.path().join("different-path.mp4");
        std::fs::copy(&source, &other).unwrap();
        reject(&Project::new(&other, vec![]).unwrap());
        std::fs::write(&source, b"modified fixture").unwrap();
        reject(&project);
        std::fs::remove_file(&source).unwrap();
        reject(&project);
    }
}
