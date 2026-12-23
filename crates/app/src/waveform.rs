use crate::theme;
use analysis::{Analyzed, Waveform};
use engine::{DeckId, DeckSnapshot};
use gpui::{
    Bounds, Hsla, IntoElement, Pixels, Styled as _, Window, canvas, fill, point, px, size, white,
};

const VISIBLE_SECONDS: f64 = 8.0;

pub fn visible_seconds(deck: &DeckSnapshot) -> f64 {
    VISIBLE_SECONDS * deck.tempo
}

/// The waveform around the playhead. Time is scaled by tempo, so synced beats line up.
pub fn scrolling(id: DeckId, deck: DeckSnapshot, loaded: Option<Analyzed>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let Some(Analyzed { track, waveform }) = loaded else {
                return;
            };
            let span = visible_seconds(&deck);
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
                paint_cue(x(deck.cue), id, bounds, window);
            }
            paint_marker(x(deck.position), px(2.0), white(), bounds, window);
        },
    )
    .size_full()
}

pub fn overview(
    id: DeckId,
    deck: DeckSnapshot,
    loaded: Option<Analyzed>,
    pointed: Option<f64>,
) -> impl IntoElement {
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
            let x = |seconds: f64| {
                bounds.origin.x + bounds.size.width * (seconds / deck.duration) as f32
            };
            paint_cue(x(deck.cue), id, bounds, window);
            if let Some(pointed) = pointed {
                let color = white().opacity(0.6);
                paint_marker(x(pointed), px(1.0), color, bounds, window);
            }
            paint_marker(shade.right(), px(2.0), white(), bounds, window);
        },
    )
    .size_full()
}

/// A flag, edged in black to stand out from a waveform of its own colour.
fn paint_cue(x: Pixels, id: DeckId, bounds: Bounds<Pixels>, window: &mut Window) {
    const FLAG: Pixels = px(8.0);
    let mut flag = bounds;
    flag.size.height = FLAG;
    let mut edge = bounds;
    edge.size.height = FLAG + px(1.0);
    paint_marker(x, px(4.0), theme::background(), bounds, window);
    paint_marker(x, FLAG + px(2.0), theme::background(), edge, window);
    paint_marker(x, px(2.0), theme::accent(id), bounds, window);
    paint_marker(x, FLAG, theme::accent(id), flag, window);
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

/// Bars sit at fixed track times so they do not shimmer as they scroll. None is thinner than a
/// device pixel or finer than the data, and none is painted that a brighter one would cover.
fn paint_bands(
    waveform: &Waveform,
    id: DeckId,
    start: f64,
    span: f64,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let pixels = f64::from(bounds.size.width) * f64::from(window.scale_factor());
    let seconds = (span / pixels).max(1.0 / Waveform::BINS_PER_SECOND);
    let first = (start / seconds).floor() as i64;
    let last = ((start + span) / seconds).ceil() as i64;
    let peaks = (first..last)
        .map(|bar| {
            // Just inside the bar's edges, so as not to read its neighbours' data.
            let from = (bar as f64 + 0.01) * seconds;
            waveform.peaks(from, from + seconds * 0.98)
        })
        .collect::<Vec<_>>();
    let x = |bar: i64| {
        bounds.origin.x + bounds.size.width * ((bar as f64 * seconds - start) / span) as f32
    };
    let middle = bounds.center().y;
    for (band, color) in theme::bands(id).into_iter().enumerate() {
        window.paint_layer(|window| {
            for (bar, peaks) in (first..last).zip(&peaks) {
                let level = peaks[band];
                if peaks[band + 1..].iter().all(|&brighter| brighter < level) {
                    let height = bounds.size.height * level;
                    let top_left = point(x(bar), middle - height / 2.0);
                    let bottom_right = point(x(bar + 1), middle + height / 2.0);
                    window.paint_quad(fill(Bounds::from_corners(top_left, bottom_right), color));
                }
            }
        });
    }
}
