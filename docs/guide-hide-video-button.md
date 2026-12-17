# How do I hide the Download video button over videos?

[← Back to docs index](README.md)

Open **Options**, and on the **General** page click **Edit...** next to **Customize MDM Download panels in browsers**. Untick **Show a download button over videos in browsers** to hide it everywhere, or list the sites under **Never show it on these sites:**. The same window makes the button smaller under **Button size:**.

## Hide it everywhere

1. Open **Downloads → Options** (or **Options** on the toolbar). The **General** page opens.
2. Click **Edit...** next to **Customize MDM Download panels in browsers**.
3. Untick **Show a download button over videos in browsers**.
4. Click **OK** in that window, and **OK** in Options.

Pages already open in the browser follow the change within a few seconds, without a reload.

![The Download panels window with Show a download button over videos in browsers ringed](images/help/howto-video-button-off.webp)
*Untick the switch at the top to hide the button on every site.*

## Hide it on one site

- In the same window, add the site to **Never show it on these sites:**. Separate several sites with spaces; wildcards such as `*.example.com` or `youtube.*` work.
- Or, on the site itself, open the button's menu (the arrow next to it) and choose **Never on** the site. MDM remembers the site. To show it there again, click **Turn on** on the button's grey **Off on this site** tab.

## Hide it on one video, or in full screen

Open the button's menu (the arrow next to it):

- **Hide on this video** (or press **Esc**) hides it on that video only.
- **Hide the download button in full screen** keeps it away while a video plays in full screen.

**✕** on the button hides it on that video too.

## Make it smaller

In the **Download panels** window, **Button size:** has a scale, **80%**, **100%** or **120%**, and three forms under it:

- **Automatic**, as installed: only the logo, the arrow and **✕** in a feed and over a small player, the button with its words over a big one.
- **Full**: the button with its words wherever they fit.
- **Compact**: only the logo, the arrow and **✕** on every video.

![The Download panels window with Button size ringed](images/help/howto-video-button-size.webp)
*Compact keeps only MDM's logo, the arrow and ✕ on every video.*

## It still shows, or it never shows

The button follows the rest of the browser integration: it doesn't show when **Use advanced browser integration** is off in **Options → General**, or when that browser is unticked under **Capture downloads from the following browsers**. Over YouTube's miniplayer it stays hidden unless the add-on's popup has **Settings → Show the download button over YouTube's miniplayer** on.

## Next steps

- [The download button over videos, in detail →](browser-integration.md#the-download-button-over-videos)
- [How do I stop MDM from catching downloads from a site? →](guide-stop-catching-downloads.md)
- [Download a video from a page →](guide-video-from-page.md)
- [All how-to guides →](how-to.md)
