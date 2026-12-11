### Fixed

- **Android browser: Video found on a page that plays a stream** ([#2479](https://github.com/anefzaoui/misterdownloadmanager/issues/2479)): a page that plays HLS or DASH through its own player gave "No video found on this page", with the computer add-on's advice. **Video found** now looks up the stream the page played, as its address pasted in **Add a link** is. When nothing is found, the message says what to do on a phone.
