---
name: Live streams and parts of videos
title: Record a live stream, download only part of a video, keep chapters
headline: Just the part you want. Live, too.
line: Stop and keep a live stream, cut a stretch out of a video, and keep its chapters or split them into files.
lede: Not every video needs downloading whole. Type where the part starts and ends and MDM brings just that. A live stream is recorded as it plays and kept when you stop. A video's chapters go into the file, or into files of their own.
description: Record a live stream and stop when you like, download only a part of a video or a song, keep a video's chapters or split it into one file per chapter, with Mister Download Manager.
group: downloading
order: 35
since: 0.6
where: Download video from a page → Part, Chapters
help: video.md#part
---

<!-- slot live-and-parts/F21: shot chapters.webp, light and dark (Embed chapters and Split into chapters ticked, and the resulting files in a folder). Alt: "The video window with Embed chapters and Split into chapters ticked" -->
<!-- slot live-and-parts/F06: shot live-recording.webp, light and dark (progress window reading Recording... with Stop and save). Alt: "A progress window reading Recording with a Stop and save button" -->

## Only a part of a video

A scene, a song in a long mix, a few minutes of a podcast. In **Download video from a page**,
tick **Only a part** and type where it starts and ends (`1:30`, `1:02:03` or seconds). Then
choose how:

- **Quick cut**: nothing is encoded again, so it is fast and loses nothing. The part may start a
  few seconds early, never late.
- **Exact cut**: starts and ends where you said. It is encoded again, so it takes longer.

From the browser, the menu of the **Download video** button over a video has **Download a part
from here...**, which starts at the moment you are watching. A part has no subtitles or chapters,
and it needs ffmpeg, which comes with MDM on Windows and which MDM installs for you elsewhere. A live stream can't be cut.

<!-- slot live-and-parts/F20: shot part-row.webp, light and dark (Download video, Part row 1:30 to 2:45, Quick cut / Exact cut). Alt: "The Part row of the video window: Only a part ticked, start and end times, quick cut or exact cut" -->

## Record a live stream

A live stream is recorded as it plays. The progress window says **Recording...**. Click **Stop
and save** when you have enough: MDM makes the recording an MP4 you can keep. The last few
seconds before you stopped may be missing. If an MP4 can't be made, you get a `.ts` file that
most players open.

A radio station or a camera feed that never says how big it is can be stopped and kept the same
way, as a finished file instead of a lost one.

## Chapters

Many videos have chapters. With **Embed chapters** ticked (it is by default), they go into the
file, so players such as VLC list them and skip between them. With **Split into chapters**
ticked, you also get one file per chapter, and the whole video is kept too. Splitting doesn't
encode again, so it's quick. A chapter can start a second or a few early. It needs ffmpeg.

## The limits, plainly

- A part can't be paused in the middle: it starts again from its beginning.
- Chapters aren't split out of a part, and an MP3, Opus or FLAC file doesn't get them.
- Closing MDM while it records stops the recording without saving it. The unfinished file stays.

See [Video downloads](/features/video.html) for everything else about videos.
