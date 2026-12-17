# Why can't MDM download a YouTube video?

[← Back to docs index](README.md)

Most often the site changed and yt-dlp, the helper that reads video pages, needs its newest version. MDM updates it by itself, and tries a failed video again with a newer one; to check now, open **Tasks → Download video from a page**, click **Helpers...** and click **Check for updates**. YouTube also needs a JavaScript runtime (Node.js), and some videos need you to be signed in.

## 1. Read the message

Point at the download's **Status** in the list, or open its progress window: it shows yt-dlp's message. The usual ones:

| The message says | What to do |
|---|---|
| *Unable to extract*, *HTTP Error 403*, *Requested format is not available* | Update yt-dlp (step 2). |
| *YouTube needs a JavaScript runtime to list its video qualities* | Install Node.js (step 3). |
| **This video needs you to be signed in**, or YouTube's *Sign in to confirm you're not a bot* | Pass your sign-in on (step 4). |
| **No video this can download on that page** | Check that the address is the video's own page, not a channel or a search. |

## 2. Update yt-dlp

1. Open **Tasks → Download video from a page**.
2. Click **Helpers...**.
3. Click **Check for updates**. Each helper then says *Up to date*, or downloads its newer version. **Update** in a helper's row gets its newest version at once.
4. Try the video again.

![Download video from a page with its Helpers... button ringed](images/help/howto-video-helpers-update.webp)
*Helpers... opens the helpers' window, with Check for updates.*

MDM does this by itself too: it checks yt-dlp a few seconds after it starts and every few hours, and when a video fails with an error that usually means yt-dlp is out of date, it looks for a newer one at once and tries that video again, once. **Keep MDM's helpers up to date automatically** in the same window turns that on or off.

If you chose your own copy of yt-dlp with **Use another program...**, MDM doesn't update it: run `yt-dlp -U`, or update it with your package manager, or click **Use MDM's own copy** to let MDM keep it current.

## 3. Install a JavaScript runtime

YouTube hides most of its video qualities behind small puzzles that yt-dlp solves with a JavaScript runtime. Without one, the list of qualities is short or the look-up fails. Click **Install Node.js** next to MDM's message, or in the **Helpers...** window. A Node.js, Deno, QuickJS or Bun already on your computer works too.

## 4. Pass your sign-in on

Some videos play only when you are signed in (age-restricted or members-only videos, and YouTube's bot check). Use the **Download video** button over the video in your browser: it passes your sign-in on. Or let yt-dlp read your browser's cookies: see [How do I download a video that needs me signed in?](guide-video-signed-in.md).

## Still not working?

- Videos protected with DRM (most paid streaming services) can't be downloaded, and MDM doesn't try.
- If yt-dlp itself can't install or update (a network that blocks GitHub), see [Why does installing yt-dlp time out?](https://misterdownloadmanager.com/faq/helper-install-timeout.html).
- Use **Help → Report a problem** and include the page's address.

## Next steps

- [If a video won't download: every message →](video.md#if-a-video-wont-download)
- [How do I choose the quality, MKV or only the sound? →](guide-video-quality-format.md)
- [Download a video from a page →](guide-video-from-page.md)
- [All how-to guides →](how-to.md)
