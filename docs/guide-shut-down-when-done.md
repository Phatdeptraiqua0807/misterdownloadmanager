# How do I make MDM shut down the computer when downloads finish?

[← Back to docs index](README.md)

Put the downloads in a queue, open the **Scheduler**, and on the queue's **Schedule** tab tick **Turn off computer when done**, then choose **Shut down**, **Sleep** or **Hibernate** and click **Apply**. When the queue is done, MDM counts down 30 seconds (with **Cancel**) and turns the computer off. To only close MDM, tick **Exit Mister Download Manager when done** instead, or **Exit MDM when all downloads finish** in **Options → Downloads**.

## Turn the computer off after a queue

1. Put the downloads in a queue: in **Download File Info** click **Download Later**, or right-click downloads in the list and choose **Add to queue**. The **Main download queue** is the usual one.
2. Open the **Scheduler**: **Scheduler** on the toolbar, or **Downloads → Scheduler**.
3. Select the queue on the left, and stay on its **Schedule** tab.
4. Tick **Turn off computer when done**, and choose **Shut down**, **Sleep** or **Hibernate**.
5. Tick **Force processes to terminate** if programs that ask to save their work would otherwise hold Windows up.
6. Click **Apply**, then **Start now** to start the queue (or let its start time start it).

![The Scheduler with Turn off computer when done ringed](images/help/howto-shutdown-queue.webp)
*On the queue's Schedule tab: Turn off computer when done, and how.*

MDM waits until no download is running or finishing any more, the ones outside the queue too, so nothing is cut off halfway. Then it shows a 30-second countdown: **Cancel** stops it, **Turn off now** goes ahead at once.

## Turn the computer off after one download

When **Show download complete dialog** is off in **Options → Downloads**, a download's progress window has an **Options on completion** tab with **Turn off computer when done** and **Exit Mister Download Manager when done** for that download alone.

## Close MDM when everything is done

- For one queue: **Exit Mister Download Manager when done**, on the queue's **Schedule** tab.
- For every download: tick **Exit MDM when all downloads finish** in **Options → Downloads**. Once nothing is downloading, waiting in a running queue or waiting for a queue's start time, MDM counts down 10 seconds (**Exit now** or **Cancel**) and exits. Torrents that are only sharing don't keep it open.

![Options, Downloads, with Exit MDM when all downloads finish ringed](images/help/howto-exit-when-done.webp)
*Exit MDM when all downloads finish: for every download, not only a queue's.*

## Next steps

- [Download overnight: a queue with a start time →](guide-download-overnight.md)
- [Queues and the Scheduler →](queues-and-scheduler.md#schedule-when-the-queue-is-done)
- [How do I download one file at a time? →](guide-one-download-at-a-time.md)
- [All how-to guides →](how-to.md)
