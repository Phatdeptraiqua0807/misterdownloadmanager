# Why does Windows Firewall ask about MDM when a torrent starts?

[← Back to docs index](README.md)

Torrents find more peers, and download faster, when other people's computers can connect to yours, and Windows Firewall blocks them until you allow it. So the first time a torrent starts, MDM asks once: **Allow** adds a rule for MDM's own program only, after Windows asks for an administrator's permission; **Not now** leaves Windows Firewall as it is. Torrents download either way.

## The question

The window is called **Torrents and Windows Firewall** and asks **Let other peers connect to Mister Download Manager?**

- **Allow** adds a rule to Windows Firewall for MDM's own program file only, for incoming connections (TCP and UDP), named **Mister Download Manager**. Windows asks for an administrator's permission once.
- **Not now** changes nothing. MDM remembers the answer and doesn't ask again.
- Closing the window without an answer asks again at the next torrent.

![The Torrents and Windows Firewall question with Allow and Not now ringed](images/help/howto-torrent-firewall.webp)
*Allow lets peers reach MDM; Not now leaves the firewall as it is.*

MDM asks only when **Accept incoming connections** is on in **Tasks → Torrent settings...**. If you never use torrents, MDM never listens for peers and never asks.

## Does it matter which I choose?

Torrents still download without the rule: MDM reaches peers itself. Only peers that try to reach MDM are blocked, so a torrent with few peers may find fewer. With many peers, you will hardly see a difference.

## Change your answer later

Open **Tasks → Torrent settings...**. The line under **Connect over uTP too (UDP)** says whether Windows Firewall lets peers connect to MDM.

- **Allow...** adds the rule (Windows asks for an administrator's permission).
- **Remove rule** takes it away again.

A portable copy's rule names that copy's own program file, so each copy has its own. Uninstalling MDM removes its rule.

Linux and macOS ask no such question for each program, so this is on Windows only.

## Next steps

- [Torrents and your security: what others can see →](torrent-security.md)
- [How do I download only some files of a torrent? →](guide-torrent-some-files.md)
- [MDM can't connect, but the browser can →](troubleshooting.md#cant-connect)
- [All how-to guides →](how-to.md)
