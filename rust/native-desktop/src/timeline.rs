use clipcaptionai_native::analysis::acoustic_review::ReviewData;
use clipcaptionai_native::analysis::{SeamFlag, Suggestion};
use iced::advanced::{
    layout, mouse, renderer,
    widget::{tree, Tree, Widget},
    Clipboard, Layout, Shell,
};
use iced::{event, Color, Element, Event, Length, Rectangle, Size, Theme};

pub const QUESTION: Color = Color::from_rgb(0.51,0.79,1.);
pub const REPLY: Color = Color::from_rgb(0.60,0.96,0.58);
pub const REACTION: Color = Color::from_rgb(1.,0.60,0.81);

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    In(u64),
    Out(u64),
    Seek(u64),
    Preview(u64),
    Open(usize),
}
#[derive(Clone, Copy, Default)]
enum Drag {
    #[default]
    None,
    In,
    Out,
    Seek,
}
pub struct SourceTimeline<'a, Message> {
    duration: u64,
    window: (u64, u64),
    selection: (u64, u64),
    playhead: u64,
    markers: Vec<(usize, &'a Suggestion)>,
    seams: &'a [SeamFlag],
    review: Option<&'a WaveformPresentation>,
    dialogue: Option<(u64,u64)>,
    reactions: Vec<u64>,
    enabled: bool,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
}
impl<'a, Message> SourceTimeline<'a, Message> {
    pub fn new(
        duration: u64,
        window: (u64, u64),
        selection: (u64, u64),
        playhead: u64,
        markers: Vec<(usize, &'a Suggestion)>,
        enabled: bool,
        on_action: impl Fn(Action) -> Message + 'a,
    ) -> Self {
        Self {
            duration,
            window,
            selection,
            playhead,
            markers,
            seams: &[],
            review: None,
            dialogue: None,
            reactions: Vec::new(),
            enabled,
            on_action: Box::new(on_action),
        }
    }
    pub fn with_evidence(mut self, dialogue: Option<(u64,u64)>, peaks: Vec<u64>) -> Self {
        self.dialogue = dialogue;
        self.reactions = peaks;
        self
    }
    pub fn with_review(mut self, review: Option<&'a WaveformPresentation>) -> Self {
        self.review = review.filter(|r| r.duration_ms == self.duration);
        self
    }
    pub fn with_seams(mut self, seams: &'a [SeamFlag]) -> Self {
        self.seams = seams;
        self
    }
}
fn x_for(ms: u64, start: u64, end: u64, bounds: Rectangle) -> f32 {
    let fraction = ms.saturating_sub(start) as f64 / end.saturating_sub(start).max(1) as f64;
    bounds.x + bounds.width * fraction.clamp(0.0, 1.0) as f32
}
fn ms_for(x: f32, start: u64, end: u64, bounds: Rectangle) -> u64 {
    let fraction = ((x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0) as f64;
    start + ((end.saturating_sub(start) as f64) * fraction).round() as u64
}
// Aggregate the complete candidate coverage to a fixed number of draw bins.
// Every range stays independently clickable through the original markers.
fn overview_runs(markers: &[(usize, &Suggestion)], duration: u64) -> Vec<(usize, usize)> {
    const BINS: usize = 1024;
    let mut changes = [0i32; BINS + 1];
    for (_, marker) in markers {
        let lo = ((marker.start_ms.min(duration) as u128 * BINS as u128 / duration.max(1) as u128)
            as usize)
            .min(BINS - 1);
        let hi = ((marker.end_ms.min(duration) as u128 * BINS as u128 / duration.max(1) as u128)
            as usize
            + 1)
        .clamp(lo + 1, BINS);
        changes[lo] += 1;
        changes[hi] -= 1;
    }
    let mut occupancy = 0;
    let mut start = None;
    let mut runs = Vec::new();
    for (i, change) in changes.into_iter().enumerate() {
        occupancy += change;
        match (start, occupancy > 0) {
            (None, true) => start = Some(i),
            (Some(a), false) => {
                runs.push((a, i));
                start = None;
            }
            _ => {}
        }
    }
    runs
}
fn tracks(bounds: Rectangle) -> (Rectangle, Rectangle) {
    (
        Rectangle {
            x: bounds.x + 10.0,
            y: bounds.y + 9.0,
            width: (bounds.width - 20.0).max(1.0),
            height: 18.0,
        },
        Rectangle {
            x: bounds.x + 10.0,
            y: bounds.y + 68.0,
            width: (bounds.width - 20.0).max(1.0),
            height: 33.0,
        },
    )
}
/// UI-only bounded representation, constructed once from validated source data.
#[derive(Debug, Clone)]
pub struct WaveformPresentation {
    pub source_sha256: String,
    pub duration_ms: u64,
    pub amplitudes: [f32; 512],
    pub strongest: Vec<usize>,
    pub events: Vec<u64>,
}
impl WaveformPresentation {
    pub fn from_review(data: &ReviewData) -> Self {
        let strongest = strongest_hints(data, 48);
        let events = strongest
            .iter()
            .map(|&i| data.reaction_hints[i].event_ms)
            .collect();
        Self {
            source_sha256: data.key.source_sha256.clone(),
            duration_ms: data.key.duration_ms,
            amplitudes: waveform_amplitudes(data),
            strongest,
            events,
        }
    }
}
fn waveform_bounds(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + 10.0,
        y: bounds.y + 30.0,
        width: (bounds.width - 20.0).max(1.0),
        height: 29.0,
    }
}
/// Max pool the source-bound amplitude samples into a bounded draw array.
fn waveform_amplitudes(data: &ReviewData) -> [f32; 512] {
    let mut result = [0.0f32; 512];
    let scale = |ms: u64| {
        ((ms.min(data.key.duration_ms) as u128 * 512 / data.key.duration_ms.max(1) as u128)
            as usize)
            .min(511)
    };
    for bin in &data.waveform {
        let level = ((bin.peak_dbfs.clamp(-60.0, 0.0) + 60.0) / 60.0) as f32;
        let lo = scale(bin.start_ms);
        let hi = scale(bin.end_ms);
        for sample in &mut result[lo..=hi] {
            *sample = sample.max(level);
        }
    }
    result
}
fn strongest_hints(data: &ReviewData, limit: usize) -> Vec<usize> {
    let mut indices = (0..data.reaction_hints.len()).collect::<Vec<_>>();
    indices.sort_by(|&a, &b| {
        data.reaction_hints[b]
            .strength
            .total_cmp(&data.reaction_hints[a].strength)
            .then_with(|| a.cmp(&b))
    });
    indices.truncate(limit);
    indices
}
fn fill<R: iced::advanced::Renderer>(renderer: &mut R, bounds: Rectangle, color: Color) {
    if bounds.width > 0.0 && bounds.height > 0.0 {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: iced::Border::default(),
                shadow: iced::Shadow::default(),
            },
            color,
        )
    }
}
fn band<R: iced::advanced::Renderer>(
    renderer: &mut R,
    bounds: Rectangle,
    a: f32,
    b: f32,
    color: Color,
) {
    fill(
        renderer,
        Rectangle {
            x: a.min(b),
            y: bounds.y,
            width: (b - a).abs().max(2.0),
            height: bounds.height,
        },
        color,
    )
}
impl<Message, Renderer> Widget<Message, Theme, Renderer> for SourceTimeline<'_, Message>
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fill,
            height: Length::Fixed(112.0),
        }
    }
    fn layout(&self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(112.0))
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Drag::None)
    }
    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) -> event::Status {
        use iced::mouse::{Button, Event as Mouse};
        if !self.enabled {
            return event::Status::Ignored;
        }
        let (overview, zoom) = tracks(layout.bounds());
        let drag = tree.state.downcast_mut::<Drag>();
        match event {
            Event::Mouse(Mouse::ButtonPressed(Button::Left)) => {
                let Some(pos) = cursor.position_over(layout.bounds()) else {
                    return event::Status::Ignored;
                };
                if overview.contains(pos) {
                    let at = ms_for(pos.x, 0, self.duration, overview);
                    if let Some((i, _)) = self
                        .markers
                        .iter()
                        .copied()
                        .filter(|(_, s)| s.start_ms <= at && at <= s.end_ms)
                        .min_by_key(|(_, s)| s.end_ms - s.start_ms)
                    {
                        shell.publish((self.on_action)(Action::Open(i)));
                    } else {
                        shell.publish((self.on_action)(Action::Preview(
                            at.min(self.duration.saturating_sub(1)),
                        )));
                    }
                    return event::Status::Captured;
                }
                if waveform_bounds(layout.bounds()).contains(pos) {
                    let at = ms_for(pos.x, 0, self.duration, waveform_bounds(layout.bounds()));
                    shell.publish((self.on_action)(Action::Preview(
                        at.min(self.duration.saturating_sub(1)),
                    )));
                    return event::Status::Captured;
                }
                if zoom.contains(pos) {
                    let a = x_for(self.selection.0, self.window.0, self.window.1, zoom);
                    let b = x_for(self.selection.1, self.window.0, self.window.1, zoom);
                    *drag = if (pos.x - a).abs() <= 10.0 && (pos.x - a).abs() <= (pos.x - b).abs() {
                        Drag::In
                    } else if (pos.x - b).abs() <= 10.0 {
                        Drag::Out
                    } else {
                        Drag::Seek
                    };
                    let at = ms_for(pos.x, self.window.0, self.window.1, zoom);
                    shell.publish((self.on_action)(match drag {
                        Drag::In => Action::In(at),
                        Drag::Out => Action::Out(at),
                        _ => Action::Seek(at),
                    }));
                    return event::Status::Captured;
                }
            }
            Event::Mouse(Mouse::CursorMoved { position }) if !matches!(drag, Drag::None) => {
                let at = ms_for(position.x, self.window.0, self.window.1, zoom);
                shell.publish((self.on_action)(match drag {
                    Drag::In => Action::In(at),
                    Drag::Out => Action::Out(at),
                    _ => Action::Seek(at),
                }));
                return event::Status::Captured;
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) if !matches!(drag, Drag::None) => {
                if matches!(drag, Drag::Seek) {
                    if let Some(p) = cursor.position() {
                        shell.publish((self.on_action)(Action::Preview(ms_for(
                            p.x,
                            self.window.0,
                            self.window.1,
                            zoom,
                        ))))
                    }
                }
                *drag = Drag::None;
                return event::Status::Captured;
            }
            _ => {}
        }
        event::Status::Ignored
    }
    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let (overview, zoom) = tracks(bounds);
        fill(renderer, bounds, Color::from_rgb8(18, 22, 30));
        fill(renderer, overview, Color::from_rgb8(39, 48, 60));
        fill(renderer, zoom, Color::from_rgb8(39, 48, 60));
        let wave = waveform_bounds(bounds);
        fill(renderer, wave, Color::from_rgb8(29, 35, 43));
        if let Some(data) = self.review {
            let amps = data.amplitudes;
            let step = wave.width / 512.0;
            for (i, level) in amps.into_iter().enumerate() {
                let h = (wave.height - 4.0) * level;
                fill(
                    renderer,
                    Rectangle {
                        x: wave.x + i as f32 * step,
                        y: wave.y + (wave.height - h) / 2.0,
                        width: step.max(0.7),
                        height: h,
                    },
                    Color::from_rgb8(92, 189, 155),
                );
            }
            for &event in &data.events {
                let x = x_for(event, 0, self.duration, wave);
                fill(
                    renderer,
                    Rectangle {
                        x: x - 1.0,
                        y: wave.y,
                        width: 2.0,
                        height: 7.0,
                    },
                    Color::from_rgb8(172, 130, 255),
                );
            }
        }
        let current = x_for(self.playhead, 0, self.duration, wave);
        fill(
            renderer,
            Rectangle {
                x: current - 1.0,
                y: wave.y,
                width: 2.0,
                height: wave.height,
            },
            Color::from_rgb8(242, 245, 249),
        );

        // Whole-source overview preserves every marker's true position.
        for (a, b) in overview_runs(&self.markers, self.duration) {
            band(
                renderer,
                overview,
                overview.x + overview.width * a as f32 / 1024.0,
                overview.x + overview.width * b as f32 / 1024.0,
                Color::from_rgb8(82, 168, 181),
            );
        }
        band(
            renderer,
            Rectangle {
                height: 4.0,
                y: overview.y + overview.height - 4.0,
                ..overview
            },
            x_for(self.window.0, 0, self.duration, overview),
            x_for(self.window.1, 0, self.duration, overview),
            Color::from_rgb8(243, 190, 83),
        );
        // Stable zoomed source ruler and draggable in/out handles.
        for i in 0..=10 {
            let x = zoom.x + zoom.width * i as f32 / 10.0;
            fill(
                renderer,
                Rectangle {
                    x,
                    y: zoom.y,
                    width: 1.0,
                    height: 5.0,
                },
                Color::from_rgb8(120, 131, 146),
            );
        }
        let a = x_for(self.selection.0, self.window.0, self.window.1, zoom);
        let b = x_for(self.selection.1, self.window.0, self.window.1, zoom);
        band(renderer, zoom, a, b, Color::from_rgb8(36, 108, 129));
        for x in [a, b] {
            fill(
                renderer,
                Rectangle {
                    x: x - 5.0,
                    y: zoom.y,
                    width: 10.0,
                    height: zoom.height,
                },
                Color::from_rgb8(243, 190, 83),
            );
        }
        // Dialogue anchors and acoustic peaks have distinct lanes. These
        // marks are passive so the handles and scrub gesture stay unchanged.
        let tick = |renderer: &mut Renderer, ms, y, color| {
            if ms >= self.window.0 && ms < self.window.1 {
                let x = x_for(ms, self.window.0, self.window.1, zoom);
                fill(renderer, Rectangle { x: x-2., y, width: 4., height: 10. }, color);
            }
        };
        if let Some((q,reply)) = self.dialogue {
            tick(renderer, q, zoom.y+8., QUESTION);
            tick(renderer, reply, zoom.y+8., REPLY);
        }
        for &ms in &self.reactions {
            tick(renderer, ms, zoom.y + zoom.height-11., REACTION);
        }
        // Seam flags are review-only orange ticks; the original words remain intact.
        for flag in self.seams {
            let at = flag.boundary_ms;
            for (track, lo, hi) in [
                (overview, 0, self.duration),
                (zoom, self.window.0, self.window.1),
            ] {
                if at >= lo && at <= hi {
                    let x = x_for(at, lo, hi, track);
                    fill(
                        renderer,
                        Rectangle {
                            x: x - 1.0,
                            y: track.y,
                            width: 2.0,
                            height: 7.0,
                        },
                        Color::from_rgb8(255, 112, 42),
                    );
                }
            }
        }
        let p = x_for(self.playhead, self.window.0, self.window.1, zoom);
        fill(
            renderer,
            Rectangle {
                x: p - 1.0,
                y: zoom.y - 4.0,
                width: 2.0,
                height: zoom.height + 8.0,
            },
            Color::from_rgb8(242, 245, 249),
        );
        let p = x_for(self.playhead, 0, self.duration, overview);
        fill(
            renderer,
            Rectangle {
                x: p - 1.0,
                y: overview.y,
                width: 2.0,
                height: overview.height,
            },
            Color::from_rgb8(242, 245, 249),
        );
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.enabled && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}
impl<'a, Message: 'a, Renderer: iced::advanced::Renderer + 'a> From<SourceTimeline<'a, Message>>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(value: SourceTimeline<'a, Message>) -> Self {
        Element::new(value)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_waveform_bins_and_hint_priority_preserve_source_positions() {
        use clipcaptionai_native::analysis::acoustic_review::{
            ReactionHint, ReviewKey, WaveformBin,
        };
        let data = ReviewData {
            key: ReviewKey {
                source_sha256: "a".repeat(64),
                source_bytes: 1,
                duration_ms: 1000,
                tool_sha256: "b".repeat(64),
            },
            frame_count: 2,
            waveform: vec![
                WaveformBin {
                    start_ms: 0,
                    end_ms: 500,
                    observed_frames: 1,
                    median_rms_dbfs: -40.0,
                    peak_dbfs: -30.0,
                    max_relative_db: 0.0,
                    low_energy_fraction: 0.0,
                    max_spectral_change: 0.0,
                },
                WaveformBin {
                    start_ms: 500,
                    end_ms: 1000,
                    observed_frames: 1,
                    median_rms_dbfs: -5.0,
                    peak_dbfs: 0.0,
                    max_relative_db: 5.0,
                    low_energy_fraction: 0.0,
                    max_spectral_change: 1.0,
                },
            ],
            reaction_hints: vec![
                ReactionHint {
                    start_ms: 0,
                    event_ms: 100,
                    end_ms: 200,
                    strength: 1.0,
                    observed_hits: 1,
                },
                ReactionHint {
                    start_ms: 600,
                    event_ms: 700,
                    end_ms: 900,
                    strength: 4.0,
                    observed_hits: 1,
                },
            ],
        };
        let bins = waveform_amplitudes(&data);
        assert_eq!(bins[0], 0.5);
        assert_eq!(bins[511], 1.0);
        assert_eq!(strongest_hints(&data, 1), vec![1]);
    }
    #[test]
    fn full_source_and_zoom_clamp_exactly() {
        let b = Rectangle {
            x: 10.0,
            y: 0.0,
            width: 1000.0,
            height: 30.0,
        };
        assert_eq!(ms_for(510.0, 0, 7_200_000, b), 3_600_000);
        assert_eq!(ms_for(-10.0, 1000, 6000, b), 1000);
        assert_eq!(ms_for(2000.0, 1000, 6000, b), 6000);
        assert!((x_for(3_600_000, 0, 7_200_000, b) - 510.0).abs() < 0.01);
    }

    #[test]
    fn actual_native_pointer_events_drag_handles_and_seek() {
        use iced::{Font, Pixels, Point};
        struct Clip;
        impl Clipboard for Clip {
            fn read(&self, _: iced::advanced::clipboard::Kind) -> Option<String> {
                None
            }
            fn write(&mut self, _: iced::advanced::clipboard::Kind, _: String) {}
        }
        let mut widget = SourceTimeline::new(
            7_200_000,
            (100_000, 200_000),
            (120_000, 160_000),
            140_000,
            vec![],
            true,
            |a| a,
        );
        let renderer = iced::Renderer::new(Font::DEFAULT, Pixels(16.0));
        let mut state = Tree::new(&widget as &dyn Widget<Action, Theme, iced::Renderer>);
        let node = widget.layout(
            &mut state,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(1000.0, 112.0)),
        );
        let layout = Layout::new(&node);
        let bounds = layout.bounds();
        let (_, zoom) = tracks(bounds);
        let mut messages = vec![];
        let mut shell = Shell::new(&mut messages);
        let mut clipboard = Clip;
        let press = Point::new(x_for(120_000, 100_000, 200_000, zoom), zoom.y + 8.0);
        let moved = Point::new(x_for(130_000, 100_000, 200_000, zoom), zoom.y + 8.0);
        assert_eq!(
            widget.on_event(
                &mut state,
                Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
                layout,
                mouse::Cursor::Available(press),
                &renderer,
                &mut clipboard,
                &mut shell,
                &bounds
            ),
            event::Status::Captured
        );
        assert_eq!(
            widget.on_event(
                &mut state,
                Event::Mouse(iced::mouse::Event::CursorMoved { position: moved }),
                layout,
                mouse::Cursor::Available(moved),
                &renderer,
                &mut clipboard,
                &mut shell,
                &bounds
            ),
            event::Status::Captured
        );
        widget.on_event(
            &mut state,
            Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
            layout,
            mouse::Cursor::Available(moved),
            &renderer,
            &mut clipboard,
            &mut shell,
            &bounds,
        );
        let wave = waveform_bounds(bounds);
        let click = Point::new(x_for(3_600_000, 0, 7_200_000, wave), wave.y + 5.0);
        assert_eq!(
            widget.on_event(
                &mut state,
                Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
                layout,
                mouse::Cursor::Available(click),
                &renderer,
                &mut clipboard,
                &mut shell,
                &bounds
            ),
            event::Status::Captured
        );
        assert!(messages.contains(&Action::Preview(3_600_000)));
        assert!(messages.contains(&Action::In(130_000)));
    }
}
