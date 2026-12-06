# Third-party files

No prebuilt programs or libraries are kept in the tree: what the build needs comes from its
official source and is checked against the checksum its source publishes.

- **Gradle** 8.14.3 itself, installed by whoever builds (CI: `gradle/actions/setup-gradle`), from
  services.gradle.org; its SHA-256 is the one Gradle publishes there (`android/README.md`). No
  wrapper is kept: its jar would be a binary in the tree.
- **rustls-platform-verifier's Android component** (MIT OR Apache-2.0): from the Maven repository
  its project publishes on GitHub (`maven-archive` branch, `android-release-support/maven/`, as
  its README's Android setup says), and only from there, checked against
  `gradle/verification-metadata.xml` (the SHA-1 the project publishes beside the file, and the
  file's SHA-256). Its version must be the one `Cargo.lock` gives
  `rustls-platform-verifier-android` (the Gradle build checks).
- **The helper programs** (Python, QuickJS), in both editions: from youtubedl-android's AAR on
  Maven Central, at build time, checked against `gradle/verification-metadata.xml`.
- **ffmpeg** 9.1, in both editions: MDM's own build (`tools/ffmpeg/build.sh android-<abi>`), made
  from ffmpeg's source and its libraries' (LAME, Opus, libvpx, OpenH264, dav1d, OpenSSL), each
  pinned by its SHA-256, with the NDK the app builds with; LGPL 3 or later (OpenSSL is Apache
  2.0), its licences in the APK's `assets/licenses/ffmpeg`.
- **yt-dlp** 2026.11.23, the Play edition's only: its release's zipapp from the project's GitHub,
  pinned by the SHA-256 its `SHA2-256SUMS` gives (`app/build.gradle.kts`), carried as
  `libytdlp.zip.so` and updated only with the app.
- **7-Zip** 26.06: built from its source, the release on its author's GitHub (`ip7z/7zip`),
  pinned by the SHA-256 GitHub publishes for it (`app/build.gradle.kts`).
- **bundletool** 1.18.3, for checking a release (`tools/android/verify-release.mjs`), not in
  the app: its jar from the project's GitHub release, pinned by the SHA-256 GitHub publishes for
  it (`tools/android/toolchain.mjs`), kept in `~/.gradle/mdm`. Gradle itself, when
  `tools/android/preflight.mjs --fix` downloads it, is checked against its pinned SHA-256 the
  same way.
- **The launcher icon** (`app/src/main/res/mipmap-*`): MDM's own
  (`crates/app/assets/icons/app/mdm-256.png`), scaled to each density by
  `tools/android/icons.py`.
