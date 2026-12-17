# How do I make MDM extract ZIP and RAR files by itself?

[← Back to docs index](README.md)

Open **Options → Archives** and tick **Extract archives when their download completes**. Every archive MDM downloads (ZIP, 7z, RAR, tar, gz, xz) is then extracted as soon as it is in, a split archive once its last volume is. 7z and RAR archives need 7-Zip, which MDM finds by itself when it is installed. **Then move the archives to the Recycle Bin** clears the archive away after a good extraction.

## Steps

1. Open **Downloads → Options** (or **Options** on the toolbar) and go to the **Archives** page.
2. Tick **Extract archives when their download completes**.
3. To clear the archive away afterwards, tick **Then move the archives to the Recycle Bin** (**Then move the archives to the Trash** on macOS and Linux). It happens only after a good extraction.
4. Under **What an archive holds goes**, choose where the files go: into a folder named after the archive when it holds several things (the default), always into such a folder, or straight into the archive's folder.
5. Click **OK**.

![Options, Archives, with Extract archives when their download completes ringed](images/help/howto-extract.webp)
*Ticked, every archive is extracted when its download completes.*

The page also says whether 7-Zip was found. **Use another program...** chooses a 7-Zip command line yourself.

## Archives with a password

**Archive passwords...** on the same page keeps the passwords MDM tries on an encrypted archive before it asks you, one per line.

## Is the file damaged?

**Test archives when their download completes, up to** (4 GB at first), on by default, reads a ZIP, 7z or RAR archive back and checks every file in it before the download counts as done. A damaged archive is offered for **Redownload**.

To check any file against the checksum its site publishes (SHA-256, MD5 and others), right-click the download and choose **Verify checksum...**. See [Verify checksum](download-list.md#verify-checksum).

## Next steps

- [Archives: every setting →](options.md#archives)
- [Extracting archives, passwords and HatchZip →](link-grabber.md)
- [All how-to guides →](how-to.md)
