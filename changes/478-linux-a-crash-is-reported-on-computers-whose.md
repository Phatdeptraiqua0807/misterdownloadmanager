### Fixed

- Linux: a crash is reported on computers whose processor doesn't offer XSAVE to programs (an older processor, or a virtual machine that doesn't pass it on). There the crash handler faulted a second time while it read the crash's details, so MDM ended without a crash report; it now reads only what the system gave it ([#1239](https://github.com/anefzaoui/misterdownloadmanager/issues/1239)).
