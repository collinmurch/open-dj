# Measuring

Write small Python scripts in scratch, with `numpy`, `scipy`, `soundfile` and `pillow` from `uv`. Work at 22 kHz
in mono, which is enough and quick.

## Where a song is

- The DJ's screen shows titles, BPM, positions, cues and loops. Read it at 10 frames a second around each
  change.
- The screen is not proof. The DJ's file may have a longer or shorter intro than yours. Trust the sound.
- Songs follow the tempo of the mix, so stretch time by the ratio of the tempos before comparing.

## Whole beats

Do this for the set, and again for `target/dj/mix/main.wav`:

1. Take 8 bars where one song plays nearly alone.
2. Make a spectrogram of about 40 bands, and keep only rises in loudness.
3. Slide it along the whole song, and score how alike they are at each beat.
4. The best score is the beat that is playing. Dance music repeats, so if several score the same, try other
   bars.

Do it at least twice for each song, and again after every jump. Ours and theirs must give the same answer.

If one song slips, so does all that follows, since each moment waits for a mark in the song before.

## Tempo

- If `late` grows steadily, the tempo is wrong, or the video runs slightly slow or fast. If the screen says
  126 and the drift is under 0.2%, write 126, and correct the speed of a copy of the recording to compare
  with.
- If `late` jumps when a song comes in, look at the app's beats for that song. They must fall on its kicks.

## Levels, bass and filters

- Compare levels only where one song plays alone. The recording may be quieter overall, so subtract that first.
- Where two play, find how much of each song's own spectrogram adds up to the recording, for each band and every
  two beats. Do the same to ours, and compare the two. The method's own errors then cancel out.
- Do this only once the beats are right. A slip looks just like a wrong level.
- A filter moves a sharp edge through the bands. A bass knob lowers only the lowest ones. The video shows which.
- Look at a picture before believing a surprising number.

## After changing how the app finds beats

The app remembers the beats of songs, so open them in a new library, as `make mix` always does.
