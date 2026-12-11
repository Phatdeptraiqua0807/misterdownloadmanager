### Fixed

- **Members-only YouTube videos of another signed-in Google account:** with several Google accounts signed in to the browser, a members-only video the YouTube tab plays for one of them (or for a brand channel) failed in MDM with "This video is available to this channel's members… Join this channel", because yt-dlp always looked it up as the browser's first account. The browser add-on now tells MDM which account the tab uses, and the Download video button and its menu look the video up as that one. Update the add-on with the app.
