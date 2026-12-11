### Fixed

- **Android: the app comes back when Android starts its screen again.** Android starts an app's
  screen again for some changes (a SIM registering, a system overlay installed, as on a phone just
  started); MDM's screen stayed black and Android said it wasn't responding. MDM now takes every
  such change in place, and when Android starts the screen again anyway (or such a change comes
  in the first instants after the start, before the screen is drawn, which ended the app), the
  app starts again with it, its downloads going on from where they were and their notifications
  taken away (none is left stuck).
