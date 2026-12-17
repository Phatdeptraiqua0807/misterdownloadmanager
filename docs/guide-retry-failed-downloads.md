# How do I make MDM retry failed downloads by itself?

[← Back to docs index](README.md)

Open **Options → Connection** and set **Retries when a download fails:** to the number of tries you want (0, the default, means never). A download that failed because of the network, a busy server or a timeout then starts again by itself, from where it stopped, a short wait apart. Connections that drop while a download runs are always retried on their own, without this setting.

## Steps

1. Open **Downloads → Options** (or **Options** on the toolbar) and go to the **Connection** page.
2. Set **Retries when a download fails:**, for example 3.
3. Click **OK**.

![Options, Connection, with Retries when a download fails ringed](images/help/howto-retries.webp)
*Retries when a download fails: how many times it starts again by itself.*

The tries are 16 seconds apart, then 30 (a busy server's own "try again after" wins), and each goes on from where the last one stopped. The download's status counts the wait down, such as "Retrying in 12 s (1 of 3)". In a queue, it keeps its place. **Stop** during the wait stops it.

Some failures are never tried again, because trying would not help: a missing file (404), a refused password, a full disk, or a file that changed on the server.

## What MDM retries without the setting

- A connection that fails while the download runs is opened again on its own; the progress window shows **Retrying** and the reason.
- A server that is down (it answers 500, 502, 504, or Cloudflare's 520 to 524 or 530) is waited out for up to 10 minutes.
- A download in a running queue that fails moves to the end of the queue and is tried again 30 seconds later. How many times is the queue's own setting: in **Scheduler**, on the queue's **Schedule** page, tick **Number of retries for each file if downloading failed :** and set the number.

## A download stays at 99%

Near the end, a connection that has nothing left to do takes over the last part of a connection that has gone quiet, so a download doesn't sit at 99% waiting for it. If one still stays there:

1. Open its progress window and look at the table: **Retrying** and the reason show what each connection is doing.
2. Click **Pause**, then **Resume**: MDM checks the file on the server is the same and goes on from where it was.
3. If the server sends no size, see [When the server never says the size](connections-and-speed.md#when-the-server-never-says-the-size).

## Next steps

- [Resume a broken download →](guide-resume-broken-download.md)
- [A download says Error →](troubleshooting.md#a-download-says-error)
- [How do I make MDM download faster with more connections? →](guide-more-connections.md)
- [All how-to guides →](how-to.md)
