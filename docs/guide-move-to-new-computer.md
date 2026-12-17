# How do I move MDM's settings and download list to a new computer?

[← Back to docs index](README.md)

On the old computer, choose **Tasks → Export → Download list backup...**: one file holds every download, your queues, categories and settings. On the new computer, install MDM and choose **Tasks → Import → Download list backup...**, and tick **Also import the settings** to bring those too. For the settings alone, **Options → Export / Import...** saves them to a file or copies them as text.

## Move everything: the list and the settings

1. On the old computer, choose **Tasks → Export → Download list backup...** and save the file (`mdm-download-list.json`).
2. Copy the file to the new computer.
3. Install MDM there, start it, and choose **Tasks → Import → Download list backup...**.
4. Pick the file. The **Import download list** window says how many downloads it holds and how many it adds.
5. To bring your settings too, tick **Also import the settings (you see each change before it is made)**.
6. Click **Import**.

Nothing imported starts by itself: unfinished downloads come in stopped, and queues come with their schedule off. Finished downloads point at their files when the same folder is on the new computer; copy the files there to keep them listed. The file holds the list, not the downloaded files, and never passwords or sign-ins.

## Only the settings

1. In **Options**, click **Export / Import...** at the bottom of the window.
2. Choose **Export to a file...** (or **Copy as text**, to paste in a mail or a chat).
3. On the new computer, open the same window and choose **Import from a file...** (or **Paste text**).
4. MDM lists every setting the import would change, its value now and the new one. Untick what you want to keep, and click **Apply**.

![Options with the Export / Import... button ringed](images/help/howto-settings-export.webp)
*Export / Import...: your settings in a file, or as text.*

Passwords, sign-ins and the download list are never in it.

## An unfinished download, with what it has so far

Right-click a stopped download and choose **Export unfinished download...**: one `.mdmpart` file holds its data so far, its address and its file name. On the other computer, **Tasks → Import → Unfinished download...** goes on from where it stopped.

## Coming from another download manager

**Tasks → Import → From IDM export file...** reads an `.ef2` export of your old list, and **From text file...** picks every web address out of a text file. See [Import your download list](https://misterdownloadmanager.com/features/import-idm.html).

## Next steps

- [Backing up the list →](download-list.md#backing-up-the-list)
- [Export and import settings, in detail →](options.md#export-and-import-settings)
- [Carry MDM on a USB stick →](guide-usb-stick.md)
- [All how-to guides →](how-to.md)
