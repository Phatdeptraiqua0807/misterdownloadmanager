### Fixed

- **Exit Mister Download Manager when done** quits MDM. A queue whose Scheduler has it ticked, or a download whose progress window's **Options on completion** says to, only hid MDM in the notification area while **Options → General → Keep running when closing the window** was on, as it is by default: its exit was taken for a click on the window's close button. It now quits as **File → Exit** does, whether the window shows or is hidden in the notification area, with the list and settings saved; closing the window yourself still keeps MDM running as that option says.
