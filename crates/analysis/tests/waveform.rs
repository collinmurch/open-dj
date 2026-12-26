use analysis::Waveform;
use engine::{Band, Track, TrackId};

#[test]
fn peaks_are_found_at_any_zoom() {
    // Silence but for a bass note from 10 s to 11 s of a minute.
    let frames = (0..60 * 8_000).map(|index| {
        let time = f64::from(index) / 8_000.0;
        let on = (10.0..11.0).contains(&time);
        [if on {
            (time * 50.0 * std::f64::consts::TAU).sin() as f32
        } else {
            0.0
        }; 2]
    });
    let waveform = Waveform::new(&Track::new(
        TrackId(1),
        8_000.0,
        frames.collect::<Vec<_>>(),
        None,
    ));
    let bass = |from, to| waveform.peaks(from, to)[Band::Low as usize];
    assert!(bass(10.5, 10.505) > 0.5);
    assert!(bass(0.0, 60.0) == 1.0);
    assert!(bass(9.0, 12.0) == 1.0);
    for (from, to) in [(0.0, 5.0), (30.0, 31.0), (-5.0, -1.0), (70.0, 80.0)] {
        assert_eq!(bass(from, to), 0.0, "{from} to {to}");
    }
}
