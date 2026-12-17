# How do I download a video that needs me signed in?

[← Back to docs index](README.md)

Use the **Download video** button over the video in your browser: it passes that page's sign-in on, with nothing to set up. For an address you paste into MDM, open **Options → Sites Logins**, set **Cookies for video sites** to **From browser:** and choose the browser you are signed in with (Firefox works best on Windows), or to **From a file:** with a cookie file you exported.

## The easy way: the button over the video

1. Sign in to the site in your browser, and open the video's page.
2. Point at the video and click **Download video** on MDM's button above it.

The button sends the page's cookies, from the window and profile you are in, for the look-up and the download. A private window's video uses that private window's sign-in only.

## For a pasted address or a playlist

1. Sign in to the site in your browser.
2. In MDM, open **Downloads → Options** and go to the **Sites Logins** page.
3. Under **Cookies for video sites**, choose **From browser:** and pick your browser.
4. Leave **Profile (optional):** empty to use the profile you used last, or type a profile's name (`Profile 1`), or choose its folder with **...**.
5. Click **OK**, and look the video up again.

![Options, Sites Logins, with Cookies for video sites ringed](images/help/howto-video-cookies.webp)
*From browser: yt-dlp reads that browser's cookies on this computer.*

Which browser:

- **Firefox** works on every system. If you signed in only moments ago with Firefox open, close it once so it writes the sign-in to its files.
- **Chrome, Edge and Brave on Windows** lock their cookies to themselves, and yt-dlp can't read them. MDM says so: choose Firefox, or use the button over the video, which works with any browser.
- On Linux, the system's keyring must be unlocked for Chrome-family browsers.

A spare account is safer: make a second profile in your browser, sign in to the site there with a spare account, and put that profile in **Profile (optional):**. A site may limit an account it sees used by a program.

## With a cookie file

When no browser on this computer is signed in, or yt-dlp can't read it:

1. Export your cookies with a browser add-on that saves a `cookies.txt` file (the Netscape format) or a JSON list.
2. In **Options → Sites Logins → Cookies for video sites**, choose **From a file:** and pick the file with **...**.
3. Click **OK**.

Each video's site gets only that site's cookies from the file. MDM only reads the file; it never changes or uploads it. Cookies never leave your computer: MDM sends them only to the video's own site, as your browser would.

## Next steps

- [Sites that want you signed in, in detail →](video.md#sites-that-want-you-signed-in)
- [Why can't MDM download a YouTube video? →](guide-youtube-video-fails.md)
- [How do I choose the quality, MKV or only the sound? →](guide-video-quality-format.md)
- [All how-to guides →](how-to.md)
