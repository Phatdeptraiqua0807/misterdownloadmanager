# How do I use a proxy or my VPN with MDM?

[← Back to docs index](README.md)

Open **Options → Proxy / Socks**, choose **Manual proxy/socks configuration**, and fill in **Proxy server address**, **Port** and **Type:** (**HTTP**, **HTTPS**, **SOCKS5** or **SOCKS4**). **Test** checks it. A VPN app usually needs nothing in MDM; to make sure MDM never goes around it, choose the VPN's adapter in **Network adapter**, which then works as a kill switch.

## Use your own proxy

1. Open **Downloads → Options** (or **Options** on the toolbar) and go to the **Proxy / Socks** page.
2. Choose **Manual proxy/socks configuration**.
3. Type the **Proxy server address** (a name, or an IP address such as `127.0.0.1`) and its **Port**.
4. Choose its **Type:**: **HTTP** for the usual web proxy, **HTTPS** for one reached over an encrypted connection, **SOCKS5** or **SOCKS4**.
5. If it needs a login, type its user name and password.
6. Click **Test**. The line beside it says how long it took and the address the internet sees, or why it failed.
7. Click **OK**.

![Options, Proxy / Socks, with Manual proxy/socks configuration, Test and Network adapter ringed](images/help/howto-proxy.webp)
*Manual proxy/socks configuration for your own proxy; Network adapter for a VPN.*

A SOCKS proxy carries every connection: downloads, FTP, video pages and MDM's own update check. With **Look up site names through the proxy** ticked (the default), your own DNS never sees which sites you visit.

Common setups:

| What you use | Type | Address and port |
|---|---|---|
| Tor Browser | **SOCKS5** | `127.0.0.1`, `9150` (the Tor service: `9050`) |
| An SSH tunnel, `ssh -D 1080 you@server` | **SOCKS5** | `127.0.0.1`, `1080` |
| Clash, v2rayN and similar programs | **HTTP** or **SOCKS5** | their mixed port, often `127.0.0.1`, `7890` |
| A proxy at work or school | usually **HTTP** | ask which, or use **Use automatic configuration script** |

To follow Windows' own proxy settings instead, choose **Use system settings**.

## Download only through your VPN

A VPN app carries all the computer's traffic, so MDM goes through it already. To make sure MDM never goes around it:

1. On the **Proxy / Socks** page, open **Network adapter** and choose your VPN's adapter (**Any (the system chooses)** is the default).
2. Click **OK**.

Every connection MDM opens then goes out through that adapter, or not at all. When the VPN disconnects, downloads stop with a message saying the adapter is not connected, and start again when it is back: nothing leaves through your normal connection.

## Torrents through the proxy

Torrents use a proxy only when it is a **SOCKS5** one and **Use the proxy** is on in **Tasks → Torrent settings...**.

## One site through a proxy

**Options → Connection → Site rules...** gives a site a proxy of its own, or none, while the others keep the one set here.

## Next steps

- [Proxy / Socks: every setting →](options.md#proxy--socks)
- [Site rules →](connections-and-speed.md#site-rules)
- [MDM can't connect, but the browser can →](troubleshooting.md#cant-connect)
- [All how-to guides →](how-to.md)
