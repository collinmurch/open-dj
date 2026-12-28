# Finding songs

Work in scratch, never in the repository.

1. Download the set: `yt-dlp -f "bv*[ext=mp4]+140" -o set.mp4 URL`.
2. Take out its sound: `ffmpeg -i set.mp4 -vn set.wav`.
3. Make a folder called `frames`, and take a picture a second: `ffmpeg -i set.mp4 -vf fps=1,scale=1280:-2 frames/%04d.jpg`.
4. List the songs from the description, the comments, and the titles on the DJ's screen. Note the exact version,
   its length and its BPM.
5. Look for each in the user's music first. Otherwise get the same version, usually the extended mix, with
   `yt-dlp -f 140`. Name it `Artist - Title (Version) [id].m4a`.
6. Prove each match by lining it up with the set, as [measuring.md](measuring.md) says. The right length is not
   enough, and a right song may still have a different intro.

The app cannot read surround AAC. Check with `ffprobe` that every song is stereo. Format 140 is.
