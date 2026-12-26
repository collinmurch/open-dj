use crate::theme;
use analysis::Waveform;
use engine::{DeckId, DeckSnapshot, LoopSnapshot, Track, db_to_gain};
use gpui::{Bounds, Hsla, IntoElement, Pixels, Styled as _, Window, canvas, fill, point, px, size};
use std::{ops::Range, sync::Arc};

const VISIBLE_SECONDS: f64 = 8.0;

/// How to draw a track.
#[derive(Clone)]
pub(crate) struct Drawn {
    /// Without its sound.
    pub(crate) track: Arc<Track>,
    pub(crate) waveform: Arc<Waveform>,
}

pub fn visible_seconds(deck: &DeckSnapshot) -> f64 {
    VISIBLE_SECONDS * deck.tempo
}

/// The waveform around the playhead. Time is scaled by tempo, so synced beats line up.
pub(crate) fn scrolling(id: DeckId, deck: DeckSnapshot, drawn: Option<Drawn>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let Some(Drawn { track, waveform }) = drawn else {
                return;
            };
            let span = visible_seconds(&deck);
            let start = deck.position - span / 2.0;
            let x = |seconds: f64| {
                bounds.origin.x + bounds.size.width * ((seconds - start) / span) as f32
            };
            paint_bands(&waveform, id, deck.eq_db, start, span, bounds, window);
            if let Some(looping) = deck.looping {
                paint_loop(looping, x, id, bounds, window);
            }
            if let Some(grid) = &track.grid {
                let frame = |seconds: f64| seconds * track.sample_rate;
                let beats = grid.beats();
                let first = beats.partition_point(|&beat| beat < frame(start));
                let last = beats.partition_point(|&beat| beat < frame(start + span));
                window.paint_layer(|window| {
                    for beat in &beats[first..last] {
                        let color = theme::bright().opacity(0.35);
                        paint_marker(x(beat / track.sample_rate), px(1.0), color, bounds, window);
                    }
                });
            }
            if (start..start + span).contains(&deck.cue) {
                paint_cue(x(deck.cue), id, bounds, window);
            }
            paint_marker(x(deck.position), px(2.0), theme::bright(), bounds, window);
        },
    )
    .size_full()
}

pub(crate) fn overview(
    id: DeckId,
    deck: DeckSnapshot,
    drawn: Option<Drawn>,
    pointed: Option<f64>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let Some(Drawn { waveform, .. }) = drawn else {
                return;
            };
            paint_bands(
                &waveform,
                id,
                deck.eq_db,
                0.0,
                deck.duration,
                bounds,
                window,
            );
            let played = (deck.position / deck.duration).clamp(0.0, 1.0) as f32;
            let mut shade = bounds;
            shade.size.width *= played;
            window.paint_quad(fill(shade, theme::well().opacity(0.6)));
            let x = |seconds: f64| {
                bounds.origin.x + bounds.size.width * (seconds / deck.duration) as f32
            };
            if let Some(looping) = deck.looping {
                paint_loop(looping, x, id, bounds, window);
            }
            paint_cue(x(deck.cue), id, bounds, window);
            if let Some(pointed) = pointed {
                let color = theme::bright().opacity(0.6);
                paint_marker(x(pointed), px(1.0), color, bounds, window);
            }
            paint_marker(shade.right(), px(2.0), theme::bright(), bounds, window);
        },
    )
    .size_full()
}

/// Shades what is repeating, however little it is.
fn paint_loop(
    looping: LoopSnapshot,
    x: impl Fn(f64) -> Pixels,
    id: DeckId,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let (left, right) = (x(looping.start), x(looping.end));
    let mut stretch = bounds;
    stretch.origin.x = left;
    stretch.size.width = (right - left).max(px(2.0));
    let color = theme::accent(id).opacity(0.35);
    window.paint_quad(fill(stretch.intersect(&bounds), color));
}

/// A flag, edged in black to stand out from a waveform of its own colour.
fn paint_cue(x: Pixels, id: DeckId, bounds: Bounds<Pixels>, window: &mut Window) {
    const FLAG: Pixels = px(8.0);
    let mut flag = bounds;
    flag.size.height = FLAG;
    let mut edge = bounds;
    edge.size.height = FLAG + px(1.0);
    paint_marker(x, px(4.0), theme::well(), bounds, window);
    paint_marker(x, FLAG + px(2.0), theme::well(), edge, window);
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

/// Each band is as tall as the EQ leaves it. Bars are a device pixel wide and sit at fixed track
/// times so they do not shimmer as they scroll. None is painted that a brighter one would cover,
/// and neighbours of the same height are painted as one, since each thing painted takes time.
fn paint_bands(
    waveform: &Waveform,
    id: DeckId,
    eq_db: [f32; 3],
    start: f64,
    span: f64,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let pixels = f64::from(bounds.size.width) * f64::from(window.scale_factor());
    let seconds = span / pixels;
    let first = (start / seconds).floor() as i64;
    let last = ((start + span) / seconds).ceil() as i64;
    let gains = eq_db.map(db_to_gain);
    let scale = window.scale_factor();
    let middle = f32::from(bounds.center().y) * scale;
    let half = f32::from(bounds.size.height) / 2.0 * scale;
    // For each band, the device pixels whose centres it reaches, as a graphics card would choose.
    let bars = smooth_peaks(waveform, first..last, seconds)
        .into_iter()
        .map(|peaks| {
            let edges = [0, 1, 2].map(|band| {
                let reach = half * (peaks[band] * gains[band]).min(1.0);
                [middle - reach, middle + reach].map(|edge| (edge - 0.5).ceil())
            });
            [0, 1, 2].map(|band| {
                let [top, bottom] = edges[band];
                let covers = |brighter: &[f32; 2]| brighter[0] <= top && brighter[1] >= bottom;
                let hidden = top == bottom || edges[band + 1..].iter().any(covers);
                (!hidden).then_some(edges[band])
            })
        })
        .collect::<Vec<_>>();
    let x = |bar: i64| {
        bounds.origin.x + bounds.size.width * ((bar as f64 * seconds - start) / span) as f32
    };
    for (band, color) in theme::bands(id).into_iter().enumerate() {
        window.paint_layer(|window| {
            let mut bar = first;
            for run in bars.chunk_by(|a, b| a[band] == b[band]) {
                let end = bar + run.len() as i64;
                if let Some([top, bottom]) = run[0][band] {
                    let top_left = point(x(bar), px(top / scale));
                    let bottom_right = point(x(end), px(bottom / scale));
                    window.paint_quad(fill(Bounds::from_corners(top_left, bottom_right), color));
                }
                bar = end;
            }
        });
    }
}

/// The peaks at the middle of each bar, on a curve (a cubic B-spline) through readings no finer than
/// the data. It passes near the readings, not through them, which also calms the ripple of a low
/// note whose every swing is longer than a reading. Zoomed out, a bar is the loudest of many readings,
/// and smoothing would only hide beats.
fn smooth_peaks(waveform: &Waveform, bars: Range<i64>, seconds: f64) -> Vec<[f32; 3]> {
    let step = seconds.max(1.0 / Waveform::BINS_PER_SECOND);
    let peaks = |reading: i64| {
        // Just inside the reading's edges, so as not to take in its neighbours' data.
        let from = (reading as f64 + 0.01) * step;
        waveform.peaks(from, from + step * 0.98)
    };
    if seconds > 4.0 / Waveform::BINS_PER_SECOND {
        return bars.map(peaks).collect();
    }
    let place = |bar: i64| (bar as f64 + 0.5) * seconds / step - 0.5;
    let first = place(bars.start).floor() as i64 - 1;
    let last = place(bars.end).floor() as i64 + 2;
    let readings = (first..=last).map(peaks).collect::<Vec<_>>();
    bars.map(|bar| {
        let place = place(bar);
        let t = (place - place.floor()) as f32;
        let nearest = (place.floor() as i64 - 1 - first) as usize;
        let weights = [
            (1.0 - t).powi(3),
            3.0 * t.powi(3) - 6.0 * t.powi(2) + 4.0,
            -3.0 * t.powi(3) + 3.0 * t.powi(2) + 3.0 * t + 1.0,
            t.powi(3),
        ];
        [0, 1, 2].map(|band| {
            let near = readings[nearest..].iter().zip(weights);
            near.map(|(reading, weight)| reading[band] * weight / 6.0)
                .sum()
        })
    })
    .collect()
}
