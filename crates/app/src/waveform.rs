use crate::theme;
use analysis::{Analyzed, Waveform};
use engine::{Band, DeckId, DeckSnapshot};
use gpui::{
    Bounds, Hsla, IntoElement, Pixels, Styled as _, Window, canvas, fill, point, px, size, white,
};

const VISIBLE_SECONDS: f64 = 8.0;

/// The waveform around the playhead. Time is scaled by tempo, so synced beats line up.
pub fn scrolling(id: DeckId, deck: DeckSnapshot, loaded: Option<Analyzed>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let Some(Analyzed { track, waveform }) = loaded else {
                return;
            };
            let span = VISIBLE_SECONDS * deck.tempo;
            let start = deck.position - span / 2.0;
            paint_bands(&waveform, id, start, span, bounds, window);

            let x = |seconds: f64| {
                bounds.origin.x + bounds.size.width * ((seconds - start) / span) as f32
            };
            if let Some(grid) = &track.grid {
                let frame = |seconds: f64| seconds * track.sample_rate;
                let beats = grid.beats();
                let first = beats.partition_point(|&beat| beat < frame(start));
                let last = beats.partition_point(|&beat| beat < frame(start + span));
                window.paint_layer(|window| {
                    for beat in &beats[first..last] {
                        let color = white().opacity(0.35);
                        paint_marker(x(beat / track.sample_rate), px(1.0), color, bounds, window);
                    }
                });
            }
            if (start..start + span).contains(&deck.cue) {
                paint_marker(x(deck.cue), px(2.0), theme::accent(id), bounds, window);
            }
            paint_marker(x(deck.position), px(2.0), white(), bounds, window);
        },
    )
    .size_full()
}

pub fn overview(id: DeckId, deck: DeckSnapshot, loaded: Option<Analyzed>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let Some(Analyzed { waveform, .. }) = loaded else {
                return;
            };
            paint_bands(&waveform, id, 0.0, deck.duration, bounds, window);
            let played = (deck.position / deck.duration).clamp(0.0, 1.0) as f32;
            let mut shade = bounds;
            shade.size.width *= played;
            window.paint_quad(fill(shade, theme::background().opacity(0.6)));
            paint_marker(shade.right(), px(2.0), white(), bounds, window);
        },
    )
    .size_full()
}

fn paint_marker(
    x: Pixels,
    width: Pixels,
    color: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let origin = point(x - width / 2.0, bounds.origin.y);
    window.paint_quad(fill(
        Bounds::new(origin, size(width, bounds.size.height)),
        color,
    ));
}

/// One bar per device pixel. Bars sit at fixed track times so they do not shimmer as they scroll.
fn paint_bands(
    waveform: &Waveform,
    id: DeckId,
    start: f64,
    span: f64,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let width = px(1.0 / window.scale_factor());
    let columns = f64::from(bounds.size.width / width);
    let seconds = span / columns;
    let first = (start / seconds).ceil() as i64;
    let last = ((start + span) / seconds).floor() as i64;
    let middle = bounds.center().y;
    for (band, color) in Band::ALL.into_iter().zip(theme::bands(id)) {
        window.paint_layer(|window| {
            for column in first..last {
                let time = column as f64 * seconds;
                let level = waveform.level(band, time, time + seconds);
                if level > 0.0 {
                    let x = bounds.origin.x + width * ((time - start) / seconds) as f32;
                    let height = bounds.size.height * level;
                    let bar = Bounds::new(point(x, middle - height / 2.0), size(width, height));
                    window.paint_quad(fill(bar, color));
                }
            }
        });
    }
}
