### Changed

- **Android: the interface is built from a phone's own parts.** Rows as wide as the screen and
  at least as tall as a thumb, top and bottom bars and sheets, dialogs and a snackbar after
  Material 3's measures, in MDM's colours; the app draws edge to edge behind the status and
  navigation bars, and its text follows the font size set in Android's settings (rows grow
  with it instead of the whole screen being zoomed). It opens on a launch screen in its own
  colours, kept until its first frame, with nothing grey in between. **Pause all** says how many
  downloads it paused, with **Undo**. A wait only shows a loader when it lasts (from 300 ms,
  then for at least half a second), so quick answers don't flicker. Lists follow the finger
  exactly and fling on when it lets go; the first swipe after a start used to do nothing, and
  a quick one stopped short. One colour rule: a screen's main button is MDM's green, a
  deletion's red, and the blue marks state and links only. On its side, the phone puts the
  pages on a rail, on the right in a right-to-left language too, its labels whole at any font
  size; at a large font the rows' icons grow with the text, and **Add link** folds to its icon
  while the list is scrolled.
