# Tutorial: resume a broken download

[← Back to docs index](README.md)

A download that stopped halfway doesn't have to start over. MDM keeps what it has and continues from there.

## After a cut connection

When the connection drops, MDM retries on its own. In the progress window, the connection table shows **Retrying** and the reason. Usually the download goes on by itself once the connection is back.

If it gives up and shows **Error**:

1. Select the download in the list.
2. Click **Resume** on the toolbar (or right-click → **Resume Download**).

## After a crash or a restart

MDM saves each download's progress as it goes, so a Windows crash, a power cut or closing MDM loses at most the last moments.

1. Start MDM. The download is in the list under **Unfinished**.
2. Select it and click **Resume**.

## When the link has expired

Many sites hand out links that only work for a while, or only while you are signed in. Resuming then fails, because the old address no longer answers.

MDM first tries to renew the link by itself. When the address stops working, it asks the page you started the download from again (the browser's tab, or the page that linked to it) and looks there for a link to the same file: the same address with a new key, or a link with the same file name. If the server answers that link with the same file (the same size), the download goes on from it where it stopped, and its log says so. This works for pages that list the file's link; a page that makes the link only when you press a button, after a countdown or a check, has none to find. Then use **Refresh download address**:

1. Right-click the download and choose **Refresh download address**. A small window opens, naming the file, and waits.
2. Go back to the page you downloaded it from, and start the download again there. **Open page** opens that page when MDM knows it (for a download the browser handed over, the page you started it from). The browser add-on hands the new link to MDM by itself: MDM checks it is the same file and gives its address to the waiting download, which continues from where it stopped. There's nothing more to do.
3. Instead of the add-on, copy the new download link (right-click → **Copy link**), then paste it into the window: **Ctrl+V**, or **Paste link**. A `thunder://`, `flashget://` or `qqdl://` link is taken as well.
4. Or edit the address by hand: **Properties...** in the window opens the download's **File Properties**; paste the link into **Address**, click **OK**, then **Resume**.

A video download works the same way. **Refresh download address** first reads the page you picked the video on by itself: when the page names the video's stream under a new key, the download takes it and goes on, with nothing more to do. When it doesn't, the window says so; then open the page (**Open page**) and pick the same video there again (the browser's video button, in the same quality; a private window's pick and a normal window's download never mix, either way), and instead of a new download, the waiting one takes the video's new address and goes on from what it has. A copied link is taken when it is the video's page, or its stream's address with a new key. A video has no file size to check beforehand: the look-up finds the same video there, or the download says why not.

The new address has to point at the same file. MDM checks its size, and the ETag, Last-Modified or digest the site gives when it knows them too, before writing anything; a web page answering in place of the file is refused. A link that doesn't match says why, and the window keeps waiting for the next one. If the file itself changed on the server, MDM stops with **the file changed on the server**.

A Rapidgator download that stopped because its link expired or was refused waits for a new address the same way, without **Refresh download address**: starting the download again in the browser is enough. For other sites, choose **Refresh download address** first. Only a download the browser hands over by itself gives its address to a waiting one: not **Download with MDM** from the right-click menu, the command line or a script, and never a private window's download, or a private window's waiting one. For Rapidgator, MDM asks the file's page you started the download from for a fresh link by itself, with your browser's sign-in, and goes on without stopping. LuluStream's links expire too: a download added with the video's own link (its watch page or player) gets a fresh one from that link by itself, and one taken from the site's **Download** button gets it from the video's page you started it from.

![File Properties with the download's address](images/help/resume-properties.webp)
*Paste the new link into Address, then resume.*

## When the file changed on the server

If the site replaced the file with a new version, the parts MDM has don't fit any more. Right-click the download and choose **Redownload** to start again from the beginning. A finished file is only replaced when the new download completes.

## When resuming isn't possible

Look at **Resume capability** in the progress window. **No** means the server can't send a file in parts. MDM then uses one connection, and a download that stops has to start over. For such servers, avoid stopping the download, and avoid a very low speed limit, which can make the server drop the connection.

When such a server also sends no size (an internet radio, a camera feed), the progress window's button reads **Stop and keep**: it is the only way to keep what arrived, as the finished file. **Stop**, **Stop All**, a queue's stop and **Cancel** keep nothing of it. See [Downloads that never end](connections-and-speed.md#downloads-that-never-end).

## Next steps

- [Connections and resuming in detail →](connections-and-speed.md#resuming)
- [Troubleshooting →](troubleshooting.md)
- [Back to the docs index →](README.md)
