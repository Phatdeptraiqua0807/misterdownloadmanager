---
name: The video button
title: Download videos from the button over the video in your browser
headline: Click the button over a video. Pick a quality. Done.
line: A button beside any video names its best quality; click it, or open its menu and pick another, and the download starts.
lede: With the MDM add-on, point at a video and a small button appears. Click it and the best quality downloads. Open its menu to pick another. MDM's main window stays out of your way: only a small progress window shows.
description: The Download video button of the Mister Download Manager browser add-on: pick a video's quality on the page, in one click, in Chrome, Edge, Brave, Opera, Vivaldi and Firefox.
group: downloading
order: 25
since: 0.6
where: Browser add-on → the button over a video
help: browser-integration.md#the-download-button-over-videos
---

<!-- slot video-button/F23: clip button-pick.webm/.mp4 + still button-pick.webp (5 s: hover a Blender film on a public player, the button names the best quality, the menu opens, one pick starts a download shown only in its progress window). Alt: "The Download video button over a video, its menu open with qualities and sizes" -->

## What it does for you

1. Point at a video on a web page.
2. A small button appears beside it. It names the best quality it found, like **1080p**.
3. Click it. The download starts, and only its progress window opens.

Want a different quality? Click the arrow for the menu. Each quality has its file type, picture
code, frame rate and size. **Most compatible (H.264 + AAC)** is the one that plays almost
everywhere. For subtitles and every other option, choose **All qualities and subtitles...**.

## It works before you press play

On many sites the button finds the video and its qualities without you starting it first.
When it can't tell which video you mean, it says so instead of guessing.

## It stays out of the way

- It sits beside the video, not over the picture, and goes faint when you stop moving the mouse.
- Make it smaller, or drag it where you like. It stays there on that site.
- It hides in full screen.
- Turn it off on one video, or for a site, from its menu. **Options → General** has the rest.
- It takes your colours: dark on a dark site, light on a light one.

<!-- slot video-button/F24: shot button-settings.webp, light and dark (Options → General → Download panels: button size and scale). Alt: "Options on its General page: the browsers MDM takes downloads from, and Customize MDM Download panels in browsers" -->

## The limits, plainly

- It needs the MDM [browser add-on](/features/browser-extension.html), and MDM installed.
- Copy-protected videos (DRM) can't be saved, and the button says so.
- If a site hides its video in a feed, the button asks you to open the post first.
- Sites change often. A video that doesn't work today may work after a tool update.

More on videos: [Video downloads](/features/video.html).
