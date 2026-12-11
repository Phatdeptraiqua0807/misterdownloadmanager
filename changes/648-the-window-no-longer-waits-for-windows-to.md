### Fixed

- The window no longer waits for Windows to look up the time zone: the queues' schedules asked for it at every moment, and once Windows took more than 8 seconds to answer, the window stopped answering meanwhile. The time zone is now looked up beside the window, again each minute, so a change of summer time still shows within a minute ([#536](https://github.com/anefzaoui/misterdownloadmanager/issues/536)).
