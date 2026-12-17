# How do I delete a download and its file?

[← Back to docs index](README.md)

Select the download and press **Shift+Delete** (or right-click it and choose **Remove with files**): MDM asks first, with **Also delete the file from disk** ticked. Click **Yes**. A finished file goes to the Recycle Bin (the Trash on macOS and Linux), so you can still restore it. A plain **Delete** takes the download off the list and keeps the file unless you tick that box.

## Steps

1. Select one or more downloads in the list. A download that is running isn't deleted: stop it first.
2. Press **Shift+Delete**, or right-click and choose **Remove with files**.
3. In the question, check that **Also delete the file from disk** is ticked, and click **Yes**.

![Confirm deletion of downloads with Also delete the file from disk ringed](images/help/howto-delete-file.webp)
*Ticked, the file goes too; unticked, only the list entry goes.*

The question says how many finished files go with the downloads, and whether the Recycle Bin can take them. A drive without a Recycle Bin (a network share, a USB stick on Windows) deletes them for good, and the question says so before anything is deleted.

To delete files for good every time, without the Recycle Bin, tick **Delete files for good, without the Recycle Bin** in **Options → General**.

## Only take it off the list

Press **Delete** (or click **Delete** on the toolbar), leave **Also delete the file from disk** unticked, and click **Yes**. The file stays where it is.

**Don't show this dialog again** in the question stops MDM from asking: **Delete** then only takes downloads off the list. **Shift+Delete** always asks, as deleting files always does. To be asked again, tick **Confirm before deleting downloads** in **Options → General**.

## Clear every finished download from the list

**Delete Completed** on the toolbar (or **Downloads → Delete All Completed**) takes every finished download off the list, with the same question. Their files stay unless you tick the box.

## Remove downloads whose file is gone

A finished download whose file was moved or deleted outside MDM is greyed in the list, and its tip says **File is missing**. **Delete Missing**, next to **Delete Completed** on the toolbar, takes these off the list after asking. It never deletes a file.

## Next steps

- [Deleting downloads, in detail →](download-list.md#deleting-downloads)
- [What does MDM do when I download a file I already have? →](guide-duplicate-downloads.md)
- [Find a download in a long list →](guide-find-in-long-list.md)
- [All how-to guides →](how-to.md)
