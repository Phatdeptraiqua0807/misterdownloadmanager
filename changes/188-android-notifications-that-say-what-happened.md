### Changed

- **Android: notifications that say what happened.** A failed download notifies (a tap opens
  MDM, where its row has **Retry**); a finished one rings as Android's notifications do, and a
  damaged archive isn't called complete; the downloads' notifications are one group, each with
  **Pause** and then **Resume**, gone when the download is removed. MDM asks to send notifications at the first download, not over the
  first start, and when they're off a notice says what that means, with **Allow**.
