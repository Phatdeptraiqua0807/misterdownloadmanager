# How do I make MDM download faster with more connections?

[← Back to docs index](README.md)

Open **Options**, go to the **Connection** page and raise **Default max. conn. number** (8 by default, up to 32; up to 128 after ticking **Allow more than 32 connections**). Click **OK**. More connections help only when the server sends each one at a limited speed and allows that many from one address. For a download that is already running, change **Number of connections:** in its progress window, on the **Speed Limiter** tab.

## For every download

1. Open **Downloads → Options** (or **Options** on the toolbar) and go to the **Connection** page.
2. Set **Default max. conn. number**: type the number or use the arrows, from 1 to 32.
3. For more than 32, tick **Allow more than 32 connections** first (up to 128).
4. Click **OK**.

![Options, Connection, with Default max. conn. number ringed](images/help/howto-connections-default.webp)
*Default max. conn. number: how many connections each download may use.*

New downloads use the new number. A stopped download resumes with it too: what is left is cut again into equal parts.

## For a download that is running

Open its progress window (double-click it in the list) and go to the **Speed Limiter** tab. **Number of connections:** takes effect at once, without starting the download again.

## For one server or site

Some servers allow only a few connections from one address, or send faster with fewer.

1. On the **Connection** page, click **New** under **Exceptions:**.
2. Type the server's name (`*.example.com` covers its subdomains) and the number of connections.
3. Click **OK**.

Rows marked **(auto)** are limits MDM learned by itself from servers that refused more connections. They fade away by themselves.

**Site rules...** on the same page sets a site's number of connections together with its User-Agent, headers and proxy.

## Why isn't it faster?

- The server may send everyone at a fixed speed, whatever the number of connections, or refuse more than one or two. MDM notices this and stops asking that server for more.
- Your connection may be the limit: compare with the speed your internet provider sells (**Options → Regional → Show download speeds in bits per second (Mbit/s)** shows speeds the way providers write them).
- A speed limit may be on: see [How do I keep some speed for everything else?](guide-keep-speed-for-everything-else.md).

## Next steps

- [How MDM uses connections →](connections-and-speed.md#how-mdm-uses-connections)
- [Why is MDM faster than a browser? →](https://misterdownloadmanager.com/faq/why-faster.html)
- [How do I use a proxy or my VPN with MDM? →](guide-use-proxy.md)
- [All how-to guides →](how-to.md)
