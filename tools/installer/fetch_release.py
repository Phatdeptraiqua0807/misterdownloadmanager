"""One file of a GitHub release, for the release builds' helpers (dump_syms, appimagetool).

    python tools/installer/fetch_release.py <owner/repo> <tag> <file name> <output path> [<sha256>]

With a sha256 it refuses a file whose hash differs, so a pinned helper can't change under the build.

With GH_TOKEN or GITHUB_TOKEN set it signs in and goes through GitHub's API: anonymous downloads
from github.com can fail while signed-in ones work. Without a token it uses the public address.
A server error or a dropped connection is tried again for several minutes.

A rate limit is tried again too. GitHub answers one with 429, or with 403 (its secondary limit, or
the hourly one used up) and says so in Retry-After, X-RateLimit-Remaining/-Reset or its message;
the wait it asks for is kept (up to MAX_WAIT). A signed-in request that is refused or rate-limited
first tries the public address, which isn't counted against the token. Any other 4xx ends the
download at once, with GitHub's message.
"""
import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.request

# Seconds to wait before each new try: about seven minutes in all.
WAITS = (5, 15, 30, 60, 90, 90, 120)
# The longest a rate limit's own wait is kept (seconds).
MAX_WAIT = 600
UA = "mdm-release-build"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """Hands a redirect back, so the token isn't sent on to the storage server."""

    def redirect_request(self, *args, **kwargs):
        return None


def _get(url, token, accept):
    headers = {"User-Agent": UA, "Accept": accept}
    if token:
        headers["Authorization"] = f"Bearer {token}"
        headers["X-GitHub-Api-Version"] = "2022-11-28"
    opener = urllib.request.build_opener(NoRedirect)
    try:
        with opener.open(urllib.request.Request(url, headers=headers), timeout=120) as r:
            return r.read()
    except urllib.error.HTTPError as e:
        if e.code not in (301, 302, 303, 307, 308):
            raise
        target = e.headers["Location"]
    req = urllib.request.Request(target, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=300) as r:
        return r.read()


def _once(repo, tag, name, token):
    if not token:
        url = f"https://github.com/{repo}/releases/download/{tag}/{name}"
        return _get(url, None, "application/octet-stream")
    api = f"https://api.github.com/repos/{repo}/releases/tags/{tag}"
    release = json.loads(_get(api, token, "application/vnd.github+json"))
    asset = next((a for a in release["assets"] if a["name"] == name), None)
    if asset is None:
        sys.exit(f"{repo} {tag} has no file named {name}")
    return _get(asset["url"], token, "application/octet-stream")


def _message(e):
    """GitHub's own words for an HTTP error (its JSON "message", or the start of the body)."""
    try:
        body = e.read() or b""
    except Exception:  # noqa: BLE001  (a body that can't be read just isn't shown)
        body = b""
    try:
        text = json.loads(body).get("message", "")
    except Exception:  # noqa: BLE001
        text = body.decode("utf-8", "replace")
    return " ".join(str(text).split())[:200]


def limit_wait(code, headers, message, now):
    """Seconds a rate-limited answer asks to wait (0 when it names no time), or None when the
    answer isn't a rate limit."""
    retry_after = (headers.get("Retry-After") or "").strip()
    remaining = (headers.get("X-RateLimit-Remaining") or "").strip()
    reset = (headers.get("X-RateLimit-Reset") or "").strip()
    limited = code == 429 or (
        code == 403 and (retry_after or remaining == "0" or "rate limit" in message.lower()))
    if not limited:
        return None
    if retry_after.isdigit():
        wait = int(retry_after)
    elif remaining == "0" and reset.isdigit():
        wait = int(reset) - int(now) + 1
    else:
        wait = 0
    return max(0, min(wait, MAX_WAIT))


def fetch(repo, tag, name):
    """The file's bytes; exits when every try failed."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    for wait in (*WAITS, None):
        limit = None
        try:
            return _once(repo, tag, name, token)
        except urllib.error.HTTPError as e:
            message = _message(e)
            problem = f"HTTP {e.code}" + (f" ({message})" if message else "")
            limit = limit_wait(e.code, e.headers, message, time.time())
            if token and (limit is not None or e.code in (401, 403)):
                # The public address isn't counted against the token, nor refused with it.
                print(f"{name}: {problem} signed in; trying the public address", flush=True)
                try:
                    return _once(repo, tag, name, None)
                except urllib.error.HTTPError as pe:
                    problem += f"; public address: HTTP {pe.code}"
                except (urllib.error.URLError, TimeoutError, ConnectionError) as pe:
                    problem += f"; public address: {pe}"
            if e.code < 500 and limit is None:
                sys.exit(f"{name}: {problem}")
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            problem = str(e)
        if wait is None:
            sys.exit(f"{name}: gave up: {problem}")
        wait = max(wait, limit or 0)
        print(f"{name}: {problem}; trying again in {wait} s", flush=True)
        time.sleep(wait)


if __name__ == "__main__":
    if len(sys.argv) not in (5, 6):
        sys.exit(__doc__)
    data = fetch(sys.argv[1], sys.argv[2], sys.argv[3])
    if len(sys.argv) == 6:
        got = hashlib.sha256(data).hexdigest()
        if got != sys.argv[5].lower():
            sys.exit(f"{sys.argv[3]}: sha256 {got}, expected {sys.argv[5]}")
    with open(sys.argv[4], "wb") as f:
        f.write(data)
