### Fixed

- **Android: downloads keep their progress in the app's own storage.** A download's resume
  state is no longer written beside the file in the phone's Download folder (where the phone's
  media database fought each save of it), but in the app's own storage; one an earlier build
  left beside its file is moved there at the start, so the download goes on from where it was.
  Long names in any script fit (a state's name keeps at most 200 bytes of the file's).
