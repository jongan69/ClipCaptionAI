//! Shared deterministic geometry and caption presentation for preview/export.
use crate::analysis::Word;
use std::{fmt, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Framing {
    #[default]
    ByRole,
    Source,
    VerticalFit,
    VerticalCrop,
    StackedTwoGuest,
}
impl Framing {
    pub const ALL: [Self; 5] = [
        Self::ByRole,
        Self::Source,
        Self::VerticalFit,
        Self::VerticalCrop,
        Self::StackedTwoGuest,
    ];
}
impl fmt::Display for Framing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ByRole => "By clip role (source / vertical)",
            Self::Source => "Source aspect (no zoom)",
            Self::VerticalFit => "Vertical 9:16 (letterbox)",
            Self::VerticalCrop => "Vertical 9:16 (manual crop)",
            Self::StackedTwoGuest => "Vertical 9:16 (manual two-guest stack)",
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderStyle {
    pub framing: Framing,
    pub focus_x: u8,
    pub focus_y: u8,
    pub bottom_x: u8,
    pub bottom_y: u8,
    pub stack_zoom: u8,
    pub burn_captions: bool,
}
impl Default for RenderStyle {
    fn default() -> Self {
        Self {
            framing: Framing::ByRole,
            focus_x: 50,
            focus_y: 50,
            bottom_x: 100,
            bottom_y: 50,
            stack_zoom: 62,
            burn_captions: false,
        }
    }
}
impl RenderStyle {
    pub fn resolved(self, vertical: bool) -> Self {
        if self.framing == Framing::ByRole {
            Self {
                framing: if vertical {
                    Framing::VerticalFit
                } else {
                    Framing::Source
                },
                ..self
            }
        } else {
            self
        }
    }
    pub fn manual(self) -> bool {
        matches!(self.framing, Framing::VerticalCrop | Framing::StackedTwoGuest)
    }
    pub fn label(self) -> &'static str {
        match self.framing {
            Framing::ByRole => "by_role",
            Framing::Source => "source",
            Framing::VerticalFit => "vertical_fit",
            Framing::VerticalCrop => "vertical_crop",
            Framing::StackedTwoGuest => "stacked_two_guest",
        }
    }
}
pub(crate) struct RenderPlan {
    pub filter: String,
    pub width: u32,
    pub height: u32,
    temporary: Option<tempfile::TempDir>,
}
impl RenderPlan {
    pub fn work_dir(&self) -> Option<&Path> {
        self.temporary.as_ref().map(|t| t.path())
    }
}
pub(crate) fn plan(
    style: RenderStyle,
    dims: (u32, u32),
    start: u64,
    end: u64,
    words: &[Word],
    preview: Option<u64>,
) -> Result<RenderPlan, String> {
    if start >= end || dims.0 == 0 || dims.1 == 0 || style.focus_x > 100 || style.focus_y > 100 || style.bottom_x > 100 || style.bottom_y > 100 || !(40..=100).contains(&style.stack_zoom) {
        return Err("Invalid render style/range.".into());
    }
    let (mut filter,width,height)=match style.framing {
        Framing::ByRole => return Err("Resolve the clip's role before rendering.".into()),
        Framing::Source=>("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_owned(),dims.0.div_ceil(2)*2,dims.1.div_ceil(2)*2),
        Framing::VerticalFit=>("scale=720:1280:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=720:1280:(ow-iw)/2:(oh-ih)/2,setsar=1".into(),720,1280),
        Framing::VerticalCrop=>{
            (format!("scale=720:1280:force_original_aspect_ratio=increase:force_divisible_by=2,crop=720:1280:(iw-ow)*{}/100:(ih-oh)*{}/100,setsar=1",style.focus_x,style.focus_y),720,1280)
        }
        Framing::StackedTwoGuest=>{
            // 720x576 panels with a dedicated 128px caption strip. Source crops
            // are exact 5:4 rectangles; both x/y locations are chosen by the user.
            // Even coordinates/dimensions preserve subsampled pixel alignment.
            let unit = ((u64::from(dims.0 / 5).min(u64::from(dims.1 / 4)) * u64::from(style.stack_zoom) / 100) / 2 * 2) as u32;
            if unit < 2 { return Err("Source is too small for a two-guest stack.".into()); }
            let cw=unit*5; let ch=unit*4;
            let offset=|available:u32,pct:u8| ((u64::from(available)*u64::from(pct)/100)/2*2) as u32;
            let tx=offset(dims.0-cw,style.focus_x); let ty=offset(dims.1-ch,style.focus_y);
            let bx=offset(dims.0-cw,style.bottom_x); let by=offset(dims.1-ch,style.bottom_y);
            (format!("split=2[guest_top][guest_bottom];[guest_top]crop={cw}:{ch}:{tx}:{ty},scale=720:576,setsar=1,pad=720:704:0:0:color=black[top];[guest_bottom]crop={cw}:{ch}:{bx}:{by},scale=720:576,setsar=1[bottom];[top][bottom]vstack=inputs=2,setsar=1"),720,1280)
        }
    };
    let mut temporary = None;
    if style.burn_captions {
        let ass = word_ass_position(words, start, end, width, height, style.framing == Framing::StackedTwoGuest)?;
        let folder = tempfile::tempdir().map_err(|e| format!("Create private captions: {e}"))?;
        std::fs::write(folder.path().join("captions.ass"), ass)
            .map_err(|e| format!("Write private captions: {e}"))?;
        if let Some(at) = preview {
            if at < start || at >= end {
                return Err("Preview caption time must be within the range.".into());
            }
            let offset = at - start;
            filter.push_str(&format!(
                ",setpts=PTS-STARTPTS+{}.{:03}/TB",
                offset / 1000,
                offset % 1000
            ));
        }
        filter.push_str(",ass=filename=captions.ass");
        temporary = Some(folder);
    }
    Ok(RenderPlan {
        filter,
        width,
        height,
        temporary,
    })
}

fn display_units(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}
fn safe_ass_text(s: &str) -> String {
    // ASS override syntax is never accepted from transcript text.
    // Fullwidth look-alikes preserve visible punctuation without allowing
    // brace/tag or backslash escape injection. The editable SRT stays exact.
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '{' => '\u{ff5b}',
            '}' => '\u{ff5d}',
            '\\' => '\u{ff3c}',
            _ => c,
        })
        .collect()
}
fn ass_time(centis: u64) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        centis / 360000,
        (centis / 6000) % 60,
        (centis / 100) % 60,
        centis % 100
    )
}
#[cfg(test)]
fn word_ass(
    words: &[Word],
    start: u64,
    end: u64,
    width: u32,
    height: u32,
) -> Result<String, String> {
    word_ass_position(words, start, end, width, height, false)
}
fn word_ass_position(words: &[Word], start: u64, end: u64, width: u32, height: u32, stacked: bool) -> Result<String, String> {
    crate::analysis::validate_words(words)?;
    let font = if stacked { 36 } else { ((width.min(height) as f64 * 0.064).round() as u32).clamp(24, 86) };
    let margin = (width as f64 * 0.09).round() as u32;
    let bottom = if stacked { 0 } else { (height as f64 * 0.13).round() as u32 };
    let alignment = if stacked { 5 } else { 2 };
    let units =
        (((width - margin * 2) as f64 / (font as f64 * 0.72)).floor() as usize).clamp(12, 45);
    let selected = words
        .iter()
        .filter(|w| w.end_ms > start && w.start_ms < end)
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Err(
            "No edited timed words overlap this clip; turn off burned captions or transcribe it."
                .into(),
        );
    }
    let mut text=format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name,Fontname,Fontsize,PrimaryColour,SecondaryColour,OutlineColour,BackColour,Bold,Italic,Underline,StrikeOut,ScaleX,ScaleY,Spacing,Angle,BorderStyle,Outline,Shadow,Alignment,MarginL,MarginR,MarginV,Encoding\nStyle: Words,Arial,{font},&H00FFFFFF,&H00FFFFFF,&H00101010,&H50000000,-1,0,0,0,100,100,0,0,1,3.5,1,{alignment},{margin},{margin},{bottom},1\n\n[Events]\nFormat: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text\n");
    let mut i = 0;
    let mut last_end = 0;
    let mut written = 0;
    while i < selected.len() {
        let mut j = i;
        let mut total = 0usize;
        while j < selected.len() && j - i < 5 {
            let len = display_units(&selected[j].text);
            if len > units * 2 {
                return Err("A timed word is too long for safe on-screen captions; split/correct it or export editable SRT only.".into());
            }
            if j > i
                && (total + 1 + len > units * 2
                    || selected[j].start_ms.saturating_sub(selected[j - 1].end_ms) > 450)
            {
                break;
            }
            total += len + usize::from(j > i);
            j += 1;
            if selected[j - 1].text.ends_with(['.', '!', '?']) {
                break;
            }
        }
        let group = &selected[i..j];
        for (k, w) in group.iter().enumerate() {
            let from = ((w.start_ms.max(start) - start) / 10).max(last_end);
            let mut until = (w.end_ms.min(end) - start).div_ceil(10);
            if let Some(next) = selected.get(i + k + 1) {
                until = until.min(next.start_ms.max(start).saturating_sub(start) / 10);
            }
            if until <= from {
                continue;
            }
            let mut phrase = String::new();
            let mut line = 0usize;
            for (n, item) in group.iter().enumerate() {
                let safe = safe_ass_text(&item.text);
                let count = display_units(&safe);
                if line > 0 {
                    if line + 1 + count > units {
                        phrase.push_str("\\N");
                        line = 0;
                    } else {
                        phrase.push(' ');
                        line += 1;
                    }
                }
                if n == k {
                    phrase.push_str("{\\c&H0066E5FF&}");
                }
                // A long individual word may wrap onto at most two rows.
                for c in safe.chars() {
                    let cells = if c.is_ascii() { 1 } else { 2 };
                    if line > 0 && line + cells > units {
                        phrase.push_str("\\N");
                        line = 0;
                    }
                    phrase.push(c);
                    line += cells;
                }
                if n == k {
                    phrase.push_str("{\\c&H00FFFFFF&}");
                }
            }
            text.push_str(&format!(
                "Dialogue: 0,{},{},Words,,0,0,0,,{phrase}\n",
                ass_time(from),
                ass_time(until)
            ));
            last_end = until;
            written += 1;
        }
        i = j;
    }
    if written == 0 {
        return Err("No visible caption intervals survive the selected timing.".into());
    }
    Ok(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn word(text: &str, start_ms: u64, end_ms: u64) -> Word {
        Word {
            text: text.into(),
            start_ms,
            end_ms,
            confidence: None,
        }
    }
    #[test]
    fn explicit_crop_and_letterbox_have_same_destination_and_no_hidden_zoom() {
        let fit = plan(
            RenderStyle {
                framing: Framing::VerticalFit,
                ..Default::default()
            },
            (1920, 1080),
            0,
            2000,
            &[],
            None,
        )
        .unwrap();
        let crop = plan(
            RenderStyle {
                framing: Framing::VerticalCrop,
                focus_x: 17,
                focus_y: 92,
                ..Default::default()
            },
            (1920, 1080),
            0,
            2000,
            &[],
            None,
        )
        .unwrap();
        assert_eq!((fit.width, fit.height), (720, 1280));
        assert_eq!((crop.width, crop.height), (720, 1280));
        assert!(fit.filter.contains("decrease") && fit.filter.contains("pad="));
        assert!(
            crop.filter.contains("increase")
                && crop.filter.contains("*17/100")
                && crop.filter.contains("*92/100")
        );
        let native = plan(
            RenderStyle {
                framing: Framing::Source,
                ..Default::default()
            },
            (1920, 1080),
            0,
            2000,
            &[],
            None,
        )
        .unwrap();
        assert_eq!((native.width, native.height), (1920, 1080));
        assert!(!native.filter.contains("scale="));
    }
    #[test]
    fn edited_words_bound_to_clip_clock_and_injection_neutralized() {
        let words = vec![
            word("before", 0, 100),
            word("Good", 1100, 1500),
            word("{\\pos(1,2)}", 1500, 1900),
            word("again", 1850, 2150),
            word("outside", 3000, 3300),
        ];
        let ass = word_ass(&words, 1000, 2200, 720, 1280).unwrap();
        assert!(ass.contains("0:00:00.10,0:00:00.50"));
        assert!(ass.contains("0:00:00.50,0:00:00.85"));
        assert!(ass.contains("0:00:00.85,0:00:01.15"));
        assert!(ass.contains("Good"));
        assert!(!ass.contains("{\\pos("));
        assert!(!ass.contains("before") && !ass.contains("outside"));
        assert!(word_ass(&words, 4000, 5000, 720, 1280).is_err());
    }
}
