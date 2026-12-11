### Fixed

- **Downloads go on after the graphics driver resets** ([#2278](https://github.com/anefzaoui/misterdownloadmanager/issues/2278)): when Windows resets the display driver (a TDR) or the graphics card is otherwise lost, MDM starts again by itself (#2130); the downloads that were running stopped there and had to be resumed by hand. They now carry on in the new copy, each from where it last saved, without opening their progress windows again. The same holds on Linux and macOS.
