use super::*;

#[test]
fn preview_filter_has_explicit_pixel_range_conversion() {
    // FFmpeg 8 may auto-negotiate JPEG full range even without the fix.
    // This contract test guards the actual explicit graph on those hosts;
    // the opt-in test below verifies decoded bytes on the local encoder.
    assert_eq!(extraction_filter(true), "showinfo");
    assert_eq!(
        extraction_filter(false),
        format!("showinfo,{JPEG_PREVIEW_FILTER}")
    );
    let (conversion, rest) = JPEG_PREVIEW_FILTER
        .split_once("out_range=full,format=yuvj420p,")
        .unwrap();
    assert!(conversion.starts_with("scale=320:180:"));
    assert!(rest.starts_with("pad=320:180:"));
}

// This fixture exercises the actual extractor on a real local encoder,
// not a mocked FFmpeg status. It is opt-in because FFmpeg/ffprobe are
// host dependencies, and does not need ImageMagick or any real media.
#[test]
#[ignore = "requires installed FFmpeg/ffprobe; synthetic local JPEG range qualification"]
fn both_preview_paths_convert_range_and_preserve_png() -> Result<()> {
    let root = std::env::temp_dir().join(format!("firevault-jpeg-range-{}", std::process::id()));
    fs::create_dir(&root)?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());

    for (width, height) in [(160, 90), (90, 160)] {
        for range in ["tv", "pc"] {
            let name = format!("{width}x{height}-{range}");
            let dir = root.join(&name);
            fs::create_dir(&dir)?;
            let raw = dir.join("authored.yuv");
            let source = dir.join("source.mkv");
            let (y, uv) = if range == "tv" {
                ([16u8, 126, 235], (96u8, 160u8))
            } else {
                ([0u8, 128, 255], (92u8, 164u8))
            };
            let mut frame = Vec::new();
            for _ in 0..height {
                for x in 0..width {
                    frame.push(y[(x * 3 / width) as usize]);
                }
            }
            for value in [uv.0, uv.1] {
                for _ in 0..height / 2 {
                    for x in 0..width / 2 {
                        frame.push(if x * 3 / (width / 2) == 1 { value } else { 128 });
                    }
                }
            }
            fs::write(&raw, frame.repeat(4))?;
            execute(
                "ffmpeg",
                &words(&[
                    "-nostdin",
                    "-v",
                    "error",
                    "-n",
                    "-threads",
                    "1",
                    "-f",
                    "rawvideo",
                    "-pixel_format",
                    "yuv420p",
                    "-video_size",
                    &format!("{width}x{height}"),
                    "-framerate",
                    "2",
                    "-colorspace",
                    "bt709",
                    "-color_range",
                    range,
                    "-i",
                    &raw.to_string_lossy(),
                    "-c:v",
                    "ffv1",
                    "-color_range",
                    range,
                    "-colorspace",
                    "bt709",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    &source.to_string_lossy(),
                ]),
            )?;
            let source_sha = hash(&source)?;
            let source_decode = execute(
                "ffmpeg",
                &words(&[
                    "-nostdin",
                    "-v",
                    "error",
                    "-threads",
                    "1",
                    "-i",
                    &source.to_string_lossy(),
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "yuv420p",
                    "-colorspace",
                    "bt709",
                    "-color_range",
                    range,
                    "-",
                ]),
            )?;
            assert_eq!(
                format!("{:x}", Sha256::digest(&source_decode.stdout)),
                hash(&raw)?,
                "lossless authored YUV fixture changed {name}"
            );

            let probe = execute(
                "ffprobe",
                &words(&[
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=color_range,pix_fmt",
                    "-of",
                    "json",
                    &source.to_string_lossy(),
                ]),
            )?;
            let meta: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
            assert_eq!(
                meta["streams"][0]["color_range"], range,
                "authored input range {name}"
            );

            let baseline = dir.join("baseline.png");
            // Exact unchanged full-resolution PNG branch from the base.
            execute(
                "ffmpeg",
                &words(&[
                    "-nostdin",
                    "-hide_banner",
                    "-nostats",
                    "-n",
                    "-threads",
                    "1",
                    "-filter_threads",
                    "1",
                    "-copyts",
                    "-ss",
                    "0.5",
                    "-i",
                    &source.to_string_lossy(),
                    "-map",
                    "0:v:0",
                    "-frames:v",
                    "1",
                    "-vf",
                    "showinfo",
                    "-threads",
                    "1",
                    &baseline.to_string_lossy(),
                ]),
            )?;
            let mut previous_samples = None;
            for full_resolution in [false, true] {
                let out = dir.join(if full_resolution {
                    "png-derived"
                } else {
                    "direct"
                });
                fs::create_dir(&out)?;
                let request = Request {
                    source: source.clone(),
                    output: out.clone(),
                    asset_id: "synthetic-range".into(),
                    identity: "a".repeat(64),
                    times: vec![0.5],
                    full_resolution,
                    transcribe: false,
                    model: None,
                    range: None,
                    cached_source_hash: None,
                };
                let frame = extract(&request, 0.5)?;
                assert!(
                    (frame.seconds - 0.5).abs() < 0.000001,
                    "presentation timestamp changed {name}"
                );
                let jpeg = out.join(&frame.preview);
                assert_eq!(hash(&jpeg)?, frame.preview_sha256);
                if full_resolution {
                    let still = out.join(frame.still.as_deref().ok_or("missing PNG still")?);
                    assert_eq!(
                        hash(&still)?,
                        hash(&baseline)?,
                        "full-resolution PNG changed {name}"
                    );
                    assert_eq!(
                        frame.still_sha256.as_deref(),
                        Some(hash(&baseline)?.as_str())
                    );
                } else {
                    assert!(frame.still.is_none());
                }
                let probe = execute(
                    "ffprobe",
                    &words(&[
                        "-v",
                        "error",
                        "-select_streams",
                        "v:0",
                        "-show_entries",
                        "stream=width,height,color_range,pix_fmt",
                        "-of",
                        "json",
                        &jpeg.to_string_lossy(),
                    ]),
                )?;
                let meta: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
                let video = &meta["streams"][0];
                assert_eq!(video["width"], 320);
                assert_eq!(video["height"], 180);
                assert_eq!(video["color_range"], "pc", "JPEG must be full range {name}");
                assert_eq!(
                    video["pix_fmt"], "yuvj420p",
                    "JPEG must decode as full-range YUV {name}"
                );
                let decoded = execute(
                    "ffmpeg",
                    &words(&[
                        "-nostdin",
                        "-v",
                        "error",
                        "-threads",
                        "1",
                        "-i",
                        &jpeg.to_string_lossy(),
                        "-frames:v",
                        "1",
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "yuvj420p",
                        "-",
                    ]),
                )?;
                assert_eq!(decoded.stdout.len(), 320 * 180 * 3 / 2);
                let picture_width = (f64::from(width)
                    * ((320. / f64::from(width)).min(180. / f64::from(height))))
                .round() as usize;
                let left = (320 - picture_width) / 2;
                let px = [
                    left + picture_width / 6,
                    left + picture_width / 2,
                    left + picture_width * 5 / 6,
                ];
                let actual = [
                    decoded.stdout[90 * 320 + px[0]],
                    decoded.stdout[90 * 320 + px[1]],
                    decoded.stdout[90 * 320 + px[2]],
                    decoded.stdout[320 * 180 + 45 * 160 + px[1] / 2],
                    decoded.stdout[320 * 180 + 160 * 90 + 45 * 160 + px[1] / 2],
                ];
                let expected = [0i16, 128, 255, 92, 164];
                for (a, e) in actual.iter().zip(expected) {
                    assert!(
                        (i16::from(*a) - e).abs() <= 6,
                        "{name} full={full_resolution}: decoded range samples {actual:?}"
                    );
                }
                if width < height {
                    assert!(
                        decoded.stdout[90 * 320 + 5] <= 4,
                        "padding must be full-range black {name}"
                    );
                    assert!(
                        (i16::from(decoded.stdout[320 * 180 + 45 * 160 + 2]) - 128).abs() <= 4,
                        "neutral padding {name}"
                    );
                }
                if let Some(prior) = previous_samples {
                    let prior: [u8; 5] = prior;
                    for (a, b) in actual.iter().zip(prior) {
                        assert!(
                            (i16::from(*a) - i16::from(b)).abs() <= 6,
                            "direct vs PNG conversion differs {name}"
                        );
                    }
                }
                previous_samples = Some(actual);
                eprintln!(
                    "{name} full={full_resolution} samples={actual:?} pts={} preview={}",
                    frame.seconds, frame.preview_sha256
                );
            }
            assert_eq!(hash(&source)?, source_sha, "source bytes changed");
        }
    }
    Ok(())
}
