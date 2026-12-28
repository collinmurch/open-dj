---
name: recreate
description: Recreate a DJ set from a YouTube video as a mix in Open DJ's language, from finding its songs to a mix that sounds the same and that a person could play. Use when given a link to a set, or asked for a mix like one.
---

# Recreate

The result is one file, `mixes/NAME.dj`, and its songs in the user's music folder.
[tech-house-2.dj](../../../mixes/tech-house-2.dj) was made this way. [AGENTS.md](../../../AGENTS.md) applies here
too. Read each reference when you get to its step, not before.

You need `yt-dlp`, `ffmpeg`, `uv` for Python, about 5 GB of scratch space, and the user's permission to download
the songs. Songs stay on this computer: never commit or share them.

1. **Get the set and its songs**, as [finding-songs.md](references/finding-songs.md) says.
2. **Write a storyboard.** For every song: when it starts and from where, every jump and loop, when it stops, and
   every move of a fader, knob or filter. Count in bars of the set. Get times from the sound, and what the hands
   did from the video.
3. **Write the whole mix**, as [writing.md](references/writing.md) says. Then perform it against the recording:
   `make mix MIX=mixes/NAME.dj MUSIC=folder RECORDING=set.wav START=seconds`. `START` is when the first song is
   first heard.
4. **Get the beats right before anything else.** Every song must play the same beat as the set, not only a beat.
   `make mix` cannot see a slip of a whole beat: [measuring.md](references/measuring.md) says how to.
5. **Get the sound right.** Set trims where a song plays alone. Then fix bass swaps, fades and filters, largest
   difference first. Change something, perform it, compare, and repeat.
6. **Make it human.** Read the mix from the top against [writing.md](references/writing.md), and compare again.
7. **Finish.** Copy only the songs used to a folder of their own in the user's music, and perform the mix from
   there. Run `make check`. Delete the video and everything else in scratch.

It is done when:

- Every song is on the same beat as the set, from its first bar to its last.
- `late` stays within about 40 ms, and does not jump.
- Each band is within 1 dB on average, and every `*` is fixed or explained.
- Nothing is silent that should not be, and nothing clips.

Tell the user what still differs, and that you measured it rather than heard it. If the app itself is wrong, fix
the app, with a test. If the language cannot say something, ask before changing it.
