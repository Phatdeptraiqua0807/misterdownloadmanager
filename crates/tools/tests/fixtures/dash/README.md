# DASH parity corpus

What `crates/tools/src/manifest/dash.rs` reads of a static DASH manifest (`.mpd`) must be what
yt-dlp lists for it (`streams_are_read_as_yt_dlp_lists_them`). Each folder is one stream, served on
this computer only, and yt-dlp's own answer for it:

- `manifest.mpd`: the MPD manifest, as served;
- `ytdlp.json`: yt-dlp's answer, trimmed to what `resolve::parse` reads: `title`, `duration`,
  `direct`, `language`, `format_id`; `subtitles` and `automatic_captions` with each file's `name`
  only; and of each format `format_id`, `ext`, `width`, `height`, `fps`, `vcodec`, `acodec`,
  `filesize`, `filesize_approx`, `tbr`, `protocol`, `language`, `dynamic_range` (each kept only
  where yt-dlp gave it, nulls included). Formats keep yt-dlp's order.

yt-dlp **2026.10.26** (the Windows `yt-dlp.exe` MDM installs). Each case ran:

    yt-dlp --ignore-config --no-update --proxy "" -J --no-playlist <address>

The cases (all served from `127.0.0.1:8095` by `capture.py`):

| Case | Path | Notes |
|---|---|---|
| `basic` | `/basic.mpd` | MP4 video (integer & fractional `frameRate`), M4A audio, VTT subtitle, `$Number$` |
| `webm` | `/webm.mpd` | Mixed WebM (VP9/Opus) + MP4/M4A |
| `timeline` | `/timeline.mpd` | `AdaptationSet`-inherited attributes and `<SegmentTimeline>` |
| `content_length` | `/content_length.mpd` | Unfragmented `<BaseURL>` with `yt:contentLength` exact sizes |
| `muxed` | `/muxed.mpd` | Single representation with both video and audio codecs |
| `dup_ids` | `/dup_ids.mpd` | Duplicate IDs (`dup-0`, `dup-1`) and extension-named IDs (`mp4`, `m4a`, `fwebm`) |
| `portrait` | `/my%20clip.mpd` | Upright video (`720x1280`, `360x640`) and percent-decoded title |
| `multilang` | `/multilang.mpd` | Multiple audio languages (`en`, `de`) and multiple subtitle tracks |
| `redirect` | `/redirect/basic.mpd` | HTTP 302 redirect to `/basic.mpd` (title from final URL) |

To make the corpus again (it rewrites these folders; nothing is asked of any other host):

    python -I crates/tools/tests/fixtures/dash/capture.py --ytdlp <yt-dlp 2026.10.26> [--out DIR]

With yt-dlp 2026.10.26 it writes these files byte for byte. A newer yt-dlp may answer otherwise:
then the test says where MDM's reading and yt-dlp's part.
