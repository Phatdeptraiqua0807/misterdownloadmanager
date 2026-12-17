# How do I choose a video's quality, MKV or only the sound?

[← Back to docs index](README.md)

Look the video up in MDM's video window, pick a line in its list (a resolution such as 1080p or 2160p, or one of the **Audio only** lines for the sound alone), and choose **MP4** or **MKV** in the box after **File name**. Then click **Download Now**. ffmpeg, which MDM offers to install, makes the MP3 and joins the best qualities.

## Open the video window

- Paste the video's page address into **Add URL** (**Ctrl+N**). MDM sees that it is a video page and opens the video window, already looking it up.
- Or open **Tasks → Download video from a page**, paste the address into **Page address** and click **Look up**.
- Or, in the browser, open the menu on the **Download video** button (the arrow next to it) and choose **All qualities and subtitles...**.

## Choose the quality (1080p, 4K)

1. Wait for the list. It shows each quality with its size, best first, then the sound alone.
2. Pick a line. A line such as `2160p MP4 · AV1 · 60 fps` says the resolution, the file, the picture's codec and the frame rate.
3. Check **Save to** and **File name**, then click **Download Now** (or **Later** to queue it).

![The video window's list of qualities with the list and the file type box ringed](images/help/howto-video-qualities.webp)
*1 pick a quality or a sound line, 2 MP4 or MKV.*

Which line to pick:

- The first line is the best the site has. AV1 makes the smallest file.
- **Most compatible (H.264 + AAC)**, second in the list, plays on the most devices, video editors and older TVs.
- `HDR` looks washed out on a screen without HDR.
- Without ffmpeg, only the qualities that come with their sound are listed: on Linux and macOS, install it when MDM offers it; on Windows it is already there.

## Download only the sound (MP3, M4A, Opus, FLAC)

Pick one of the lines at the end of the list:

- **Audio only, original**: the site's own sound file, not converted (M4A or WebM). The best sound in the smallest file.
- **Audio only MP3**: at its best variable bitrate, or at 320, 256, 192 or 128 kbps, for players that take only MP3.
- **Audio only OPUS** and **Audio only FLAC**.

**Put the video's thumbnail in the audio file as its cover** is ticked for a sound alone.

In the browser, the **Download video** button's menu has the same choice: **Audio only** keeps only the sound lines.

## Save as MKV instead of MP4

The box after **File name** chooses the file:

- **MP4**, the default, plays on the most devices, editors and TVs.
- **MKV** copies every stream as it comes, with the subtitles you chose as tracks of their own. Nothing is encoded again.

MDM keeps your choice for the next video, a playlist's videos, and the button in the browser. The box needs ffmpeg; without it, it is greyed.

## Next steps

- [Choose the quality: every detail →](video.md#choose-the-quality)
- [How do I download a video's subtitles? →](guide-video-subtitles.md)
- [Why can't MDM download a YouTube video? →](guide-youtube-video-fails.md)
- [All how-to guides →](how-to.md)
