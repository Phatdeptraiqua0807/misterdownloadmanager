### Fixed

- Windows: a dialog opened from the main window (**About**, for one), brought back with MDM's taskbar button and closed with **OK**, left the keyboard on the taskbar: Windows doesn't hand it to the owner there, and the main window behind stayed without it, looking as if it had been put away. The main window now comes back to the front when such a dialog closes, and never over another program ([#1852](https://github.com/anefzaoui/misterdownloadmanager/issues/1852); thanks to [@wmwlwmwl](https://github.com/wmwlwmwl)).
