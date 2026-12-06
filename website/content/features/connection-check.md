---
name: Connection check
title: Why the download manager can't connect, and the fix
headline: When the browser connects and MDM can't, it tells you why.
line: An antivirus, a firewall rule, a proxy, a DNS or a VPN in the way, named, with the steps to fix it.
lede: A new program on your computer is often stopped by a security program that already lets your browser through. When MDM's connections fail, it works out what on your computer is in the way and shows the steps for that very program.
description: When Mister Download Manager can't reach servers while the browser can, it finds out why on your computer (antivirus, firewall rule, proxy, DNS, VPN) and shows the fix.
group: network
order: 225
since: 0.6
where: Shown on its own, in the window Why MDM can't connect, after downloads fail to connect
help: troubleshooting.md#cant-connect
---

## The cause, in plain words

When a download can't connect, or MDM's own update check fails, MDM looks at your computer: which
security programs filter outgoing connections, whether a Windows Firewall rule blocks MDM, whether
the proxy or the DNS set in its options answers, and whether a VPN is connected. The failed
download's reason says the cause in a few words, and the first time it shows, the window **Why MDM
can't connect** gives the steps.

It looks only at your own computer and sends nothing anywhere. So that one dead server never blames
your antivirus, MDM waits until a second server fails too (or its update check does) before it
names a likely cause; when the system itself refused the connection, it says so at once.

## Steps for your program

It knows where to allow MDM in Windows Security, Avast, AVG, Kaspersky, ESET, Norton, Bitdefender
and McAfee on Windows, Little Snitch and LuLu on macOS, and OpenSnitch and ufw on Linux. For any
other, it tells you where to look. macOS's own firewall only filters incoming connections, so it
never blocks MDM.

On Windows, **Firewall settings** opens **Allow an app through firewall**. When a Windows Firewall
rule blocks MDM's own program, **Unblock** turns off just that rule, after Windows asks for your
permission, and nothing else.

## Proxies, DNS, VPNs and HTTPS scanning

A proxy that doesn't answer, a DNS chosen in **Options → Connection → DNS** that doesn't answer
while the system's does, a VPN that stops servers from answering, or an antivirus that reads HTTPS
connections: each gets its own short explanation and the fix.
