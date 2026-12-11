### Added

- **Add torrent** can save a multi-file BitTorrent download directly in **Save to**: untick **Create a folder for this torrent**. Internal folders, existing-file prompts and resume paths stay intact; a shared destination cannot be moved or renamed as the torrent's own folder ([discussion #965](https://github.com/anefzaoui/misterdownloadmanager/discussions/965)).
  An older MDM does not know that such a torrent's folder is shared, so do not Move, Rename or Delete it there: its Delete with files removes every file of the torrent in **Save to**, those you agreed to use included, and **Save to** itself if that is then empty. This version recognises the torrent again afterwards.
