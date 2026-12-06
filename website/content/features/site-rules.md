---
name: Site rules
title: Per-site proxy, User-Agent and connection settings for downloads
headline: Say it once, for that site.
line: Give one site its own proxy, its own name, its own headers or fewer connections, and leave everything else alone.
lede: Some sites want a proxy and the rest don't. Some turn away anything that isn't a browser. Some allow only a few connections. Site rules let you say what to do for each site once, so you stop changing settings back and forth.
description: Site rules in Mister Download Manager: a proxy, a User-Agent, extra headers, a number of connections or a browser-like connection for one site only, with wildcards like *.example.com.
group: network
order: 225
since: 0.6
where: Options → Connection → Site rules...
help: connections-and-speed.md#site-rules
---


## When you need it

- **One site needs a proxy.** Your other downloads should go straight out.
- **One site refuses MDM.** It wants a certain User-Agent, an extra header, or a connection that
  looks like a browser's from the first request.
- **One site allows only a few connections.** You'd rather say so than have downloads fail.

Open **Options → Connection → Site rules...**, add a rule, and fill in only what that site needs.
Everything you leave empty works as before.

<!-- slot site-rules/F56: shot site-rules-window.webp, light and dark (Options → Connection → Site rules... with one rule and its Proxy choice). Alt: "Options on its Connection page: connections per download, exceptions by server, DNS, and Site rules... for connection settings by site" -->

## What a rule can set

- **Site**: `example.com`, or `*.example.com` for all its subdomains. Put a narrower rule above
  a wider one.
- **Proxy**: *As in Options*, *No proxy* (straight to the site), or *This proxy*: HTTP, HTTPS,
  SOCKS5 or SOCKS4, with a user name and password if it needs them. The password is kept in the
  system's keychain.
- **User-Agent**: the name MDM gives itself to that site.
- **Request headers**: one a line, like `Accept-Language: de`.
- **Number of connections**: the site's own number.
- **Always connect the way a browser does**: for sites that let only browsers through.

A rule's proxy also carries the look-up for video and gallery pages of that site, so the video
comes from the same address as the page. The network adapter you chose in Options, and its kill
switch, still hold every connection.

## One download only

A stopped download's **Properties → Connection...** changes its own proxy, headers and
connections when it goes on. MDM checks the file is still the same before it writes anything, so
a changed setting never mixes two files.

## A site's own certificate

A NAS or a router often has a certificate it made for itself. When you start a download from
one, MDM shows the certificate's fingerprint and asks **Continue** once or **Always** for that
site. It asks only for downloads you start yourself.

## Limits, plainly

- A site rule makes MDM connect the way a browser does. It doesn't solve a captcha, and it isn't
  a way into paid or copy-protected content.
- Rules apply to downloads MDM's own engine makes. Torrents use SOCKS5 proxies only.
- The command line follows your rules too, unless you give the same thing on the command line.

For the proxy settings that apply to everything, see [DNS and proxies](/features/dns-proxies.html).
