### Fixed

- **Android: Add a link waits for you to finish typing** ([#2480](https://github.com/anefzaoui/misterdownloadmanager/issues/2480)): editing the address in the **Add a link** sheet asked the server about every character typed or deleted, and a valid address typed quickly could show **Invalid address**. The sheet now looks the address up once you stop typing for a second, at once after **Paste** or the keyboard's **Go**, and drops the look-up it no longer needs; **Start download** and **Download later** wait for it (thanks to [@zhangkom](https://github.com/zhangkom)).
