use std::fs;
use std::io::Write;
use std::path::Path;

const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub struct Captions(Vec<Cue>);

struct Cue {
    start: u64,
    end: u64,
    body: String,
}

impl Captions {
    /// Convert the editable source-bound word clock to sidecar cues.
    pub fn from_words(words: &[crate::analysis::Word]) -> Result<Self, String> {
        crate::analysis::validate_words(words)?;
        Ok(Self(
            words
                .iter()
                .map(|w| Cue {
                    start: w.start_ms,
                    end: w.end_ms,
                    body: w.text.clone(),
                })
                .collect(),
        ))
    }

    pub fn read(input: &Path) -> Result<Self, String> {
        use std::io::Read;

        let metadata = fs::metadata(input).map_err(|error| format!("Open captions: {error}"))?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES {
            return Err("Choose a local SRT file no larger than 4 MiB.".into());
        }
        let file = fs::File::open(input).map_err(|error| format!("Open captions: {error}"))?;
        let mut text = String::new();
        file.take(MAX_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|error| format!("Read captions: {error}"))?;
        if text.len() as u64 > MAX_BYTES {
            return Err("Choose an SRT file no larger than 4 MiB.".into());
        }
        parse_cues(text.trim_start_matches('\u{feff}')).map(Self)
    }

    pub fn write_trimmed(&self, output: &Path, start: u64, end: u64) -> Result<bool, String> {
        use std::fmt::Write as _;

        if start >= end {
            return Err("The end time must be after the start time.".into());
        }
        let mut trimmed = String::new();
        let mut index = 0;
        for cue in &self.0 {
            let from = cue.start.max(start);
            let to = cue.end.min(end);
            if from < to {
                index += 1;
                writeln!(
                    trimmed,
                    "{index}\n{} --> {}\n{}\n",
                    format_time(from - start),
                    format_time(to - start),
                    cue.body
                )
                .expect("writing to a String cannot fail");
            }
        }
        if trimmed.is_empty() {
            return Ok(false);
        }
        write_export(output, &trimmed)?;
        Ok(true)
    }
}

pub fn trim_file(input: &Path, output: &Path, start: u64, end: u64) -> Result<(), String> {
    if Captions::read(input)?.write_trimmed(output, start, end)? {
        Ok(())
    } else {
        Err("No caption cues overlap this range.".into())
    }
}

fn write_export(output: &Path, trimmed: &str) -> Result<(), String> {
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

fn parse_cues(source: &str) -> Result<Vec<Cue>, String> {
    let mut cues = Vec::new();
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
        cues.push(Cue {
            start: from,
            end: to,
            body: body.join("\n"),
        });
    }
    Ok(cues)
}
