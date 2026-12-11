### Fixed

- **Android browser: a link handed to it while it shows a page loads** ([#2613](https://github.com/anefzaoui/misterdownloadmanager/issues/2613)): a link shared to MDM or opened from another app while MDM's browser was showing a page opened a new tab that stayed blank. Bringing MDM to the front ended the old browser screen after the new one had shown the link's tab, and the old one took every tab's page with it as it went; it now lets go only of what is still its own.
