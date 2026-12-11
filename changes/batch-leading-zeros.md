### Fixed

- **Batch download keeps the zeros you type** ([#2977](https://github.com/anefzaoui/misterdownloadmanager/issues/2977)): a number typed in **From** or **To** with a zero in front (`01`) gives addresses with it (`ep01.mp4` ... `ep12.mp4`), and **Wildcard size** shows the width it took. The box wrote `01` back as `1` and the zero was lost.
