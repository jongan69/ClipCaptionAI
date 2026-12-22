use std::fs;
use std::io::Write;
use std::path::Path;

pub const NO_OVERLAP: &str = "No caption cues overlap this range.";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub fn trim_file(input: &Path, output: &Path, start: f64, end: f64) -> Result<(), String> {
    let start = milliseconds(start)?;
    let end = milliseconds(end)?;
    if start >= end {
        return Err("The end time must be after the start time.".into());
    }
    let metadata = fs::metadata(input).map_err(|error| format!("Open captions: {error}"))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("Choose an SRT file no larger than 4 MiB.".into());
    }
    let source = fs::read_to_string(input).map_err(|error| format!("Read captions: {error}"))?;
    let normalized = source.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let trimmed = trim_cues(&normalized, start, end)?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut draft = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("Prepare captions export: {error}"))?;
    draft
        .write_all(trimmed.as_bytes())
        .and_then(|()| draft.as_file().sync_all())
        .map_err(|error| format!("Write captions: {error}"))?;
    draft
        .persist_noclobber(output)
        .map_err(|error| format!("Save captions: {error}"))?;
    Ok(())
}

fn milliseconds(seconds: f64) -> Result<u64, String> {
    if !(0.0..=359_999.999).contains(&seconds) {
        return Err("Enter a timestamp from 00:00:00,000 to 99:59:59,999.".into());
    }
    Ok((seconds * 1000.0).round() as u64)
}

fn timestamp(value: &str) -> Result<u64, String> {
    let invalid = || format!("Invalid SRT timestamp: {value}");
    let (clock, millis) = value.trim().split_once(',').ok_or_else(invalid)?;
    let mut parts = clock.split(':');
    let parse = |part: Option<&str>, width| {
        part.filter(|part| part.len() == width && part.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|part| part.parse::<u64>().ok())
            .ok_or_else(invalid)
    };
    let hours = parse(parts.next(), 2)?;
    let minutes = parse(parts.next(), 2)?;
    let seconds = parse(parts.next(), 2)?;
    let millis = parse(Some(millis), 3)?;
    if parts.next().is_some() || minutes > 59 || seconds > 59 {
        return Err(invalid());
    }
    Ok(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis)
}

fn format_time(millis: u64) -> String {
    let hours = millis / 3_600_000;
    let minutes = millis / 60_000 % 60;
    let seconds = millis / 1000 % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02},{:03}", millis % 1000)
}

fn trim_cues(source: &str, start: u64, end: u64) -> Result<String, String> {
    use std::fmt::Write as _;

    let mut output = String::new();
    let mut index = 0;
    let mut lines = source.lines().peekable();
    while lines.peek().is_some() {
        let block = lines
            .by_ref()
            .skip_while(|line| line.trim().is_empty())
            .take_while(|line| !line.trim().is_empty())
            .collect::<Vec<_>>();
        if block.is_empty() {
            break;
        }
        let [number, timing, body @ ..] = block.as_slice() else {
            return Err("An SRT cue is missing its timing line.".into());
        };
        if number.trim().parse::<u64>().is_err() || body.is_empty() {
            return Err("An SRT cue must have a numeric index and caption text.".into());
        }
        let (from, to) = timing.split_once("-->").ok_or("Invalid SRT timing line.")?;
        let from = timestamp(from)?;
        let to = timestamp(to)?;
        if from >= to {
            return Err("An SRT cue ends before or at its start.".into());
        }
        let clipped_from = from.max(start);
        let clipped_to = to.min(end);
        if clipped_from < clipped_to {
            index += 1;
            writeln!(output, "{index}").expect("writing to a String cannot fail");
            writeln!(
                output,
                "{} --> {}",
                format_time(clipped_from - start),
                format_time(clipped_to - start)
            )
            .expect("writing to a String cannot fail");
            for line in body {
                writeln!(output, "{line}").expect("writing to a String cannot fail");
            }
            output.push('\n');
        }
    }
    if index == 0 {
        return Err(NO_OVERLAP.into());
    }
    Ok(output)
}
