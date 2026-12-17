# How do I download one file at a time?

[← Back to docs index](README.md)

Put the downloads in a queue, open the **Scheduler**, and on the queue's **Files in the queue** tab set **Download [N] files at the same time** to 1. Click **Apply**, then start the queue. MDM then downloads the queue's files one after the other, in the order the list shows. Downloads you start yourself with **Start Download** run at once, outside the queue.

## Steps

1. Add the downloads to a queue instead of starting them: in **Download File Info** click **Download Later**, or select downloads in the list, right-click them and choose **Add to queue**. The **Main download queue** is the usual one.
2. Open the **Scheduler**: **Scheduler** on the toolbar, or **Downloads → Scheduler**.
3. Select the queue on the left and open its **Files in the queue** tab.
4. Set **Download [N] files at the same time** to 1 (four is the default).
5. Click **Apply**.
6. Click **Start now**, or **Start Queue** on the toolbar for the **Main download queue**.

![The Scheduler's Files in the queue tab with the number of files at the same time ringed](images/help/howto-one-at-a-time.webp)
*Download 1 files at the same time: one after the other.*

The list in that tab shows the order they run in. Drag a file to the line where you want it, or use the arrow buttons, then click **Apply**.

## Stop MDM from asking which queue

When you click **Download Later**, MDM asks which queue. To put every download in the **Main download queue** without asking, untick **Show queue selection panel on pressing "Download Later" button** in **Options → Downloads**. **Show queue selection panel on closing batch download dialogs** does the same for Link grabber and batch downloads.

## Add every new download to the queue

To have every new download wait in the queue instead of starting at once, open **Options → Downloads**, untick **Show start download dialog** and tick **Do not start downloading, only add files to the queue**.

## A failed download in a queue

When a download in a running queue fails, it moves to the end of the queue and is tried again 30 seconds later. The queue stops when nothing is left to download.

## Next steps

- [Queues and the Scheduler →](queues-and-scheduler.md)
- [Download overnight →](guide-download-overnight.md)
- [How do I make MDM shut down the computer when downloads finish? →](guide-shut-down-when-done.md)
- [All how-to guides →](how-to.md)
