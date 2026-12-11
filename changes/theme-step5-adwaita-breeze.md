### Changed

- **Themes: Adwaita's and Breeze's title bars drawn the same by every renderer** (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729)): MDM now composes these two title bars itself, as it does Windows 11's and Metro's: the round buttons' edges are shaded pixel by pixel by MDM instead of by the graphics card, so Direct3D, OpenGL and the software renderer show the same picture. A theme file can now set the colours of these round buttons for each state in its `[chrome]` table.
