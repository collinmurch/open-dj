use engine::Frame;
use host::bridge;

/// Plays a tone across two clocks for five minutes. Returns the steepest jump and how many
/// output frames were silent once settled.
fn cross(from_rate: f64, to_rate: f64, blocks: [usize; 2]) -> (f32, usize) {
    let (mut feed, mut drain) = bridge(from_rate.round(), to_rate.round());
    let tone = |index: usize| {
        let time = index as f64 / from_rate.round();
        [(time * 220.0 * std::f64::consts::TAU).sin() as f32; 2]
    };
    let (mut sent, mut received) = (0, 0);
    let mut last = Frame::default();
    let (mut steepest, mut quiet) = (0.0f32, 0);
    while (received as f64) < to_rate * 300.0 {
        if sent as f64 / from_rate <= received as f64 / to_rate {
            let block = (sent..sent + blocks[0]).map(tone).collect::<Vec<_>>();
            feed.push(&block);
            sent += blocks[0];
        } else {
            let mut block = vec![Frame::default(); blocks[1]];
            drain.pull(&mut block);
            for frame in block {
                received += 1;
                if received as f64 > to_rate * 3.0 {
                    steepest = steepest.max((frame[0] - last[0]).abs());
                    quiet += usize::from(frame == [0.0; 2]);
                }
                last = frame;
            }
        }
    }
    (steepest, quiet)
}

#[test]
fn sound_crosses_unmatched_clocks_without_a_gap() {
    std::thread::scope(|scope| {
        for (from, to, blocks) in [
            (48_000.0, 48_000.0 * 1.0005, [512, 512]),
            (48_000.0, 48_000.0 * 0.9995, [512, 480]),
            (44_100.0, 48_000.0 * 1.0002, [1_024, 256]),
            (96_000.0, 44_100.0 * 0.9998, [128, 1_024]),
            (48_000.0, 48_000.0 * 1.0003, [512, 4_096]),
        ] {
            scope.spawn(move || {
                let (steepest, quiet) = cross(from, to, blocks);
                let smooth = 220.0 * std::f32::consts::TAU / to as f32 * 1.02;
                assert!(steepest < smooth, "{from} to {to} jumped by {steepest}");
                assert!(quiet < 5, "{from} to {to} fell silent {quiet} times");
            });
        }
    });
}
