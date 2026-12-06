#!/usr/bin/env python3
"""MDM's own ffmpeg (tools/ffmpeg/build.sh) put through every command line MDM and yt-dlp run
with it: merging, the fix-ups, a live stream's recording (HLS over HTTP and HTTPS, AES-128),
parts cut quickly and exactly, Audio only's formats, subtitles, chapters, covers, ffprobe's
checks. A component missing from tools/ffmpeg/components.txt fails one of them.

    python3 tools/ffmpeg/test.py media <a full ffmpeg> <dir>   # the test media (any full build)
    python3 tools/ffmpeg/test.py run <the build's bin dir> <media dir> [--work DIR]
    python3 tools/ffmpeg/test.py run <lib/<abi> dir, or one on the device> <media dir> --adb SERIAL

`media` makes a few seconds of each kind of file a site sends (H.264, HEVC, AV1, VP9, AAC, Opus,
MP3, Vorbis, MPEG-TS, an encrypted HLS stream, pictures, subtitles, chapters) and a certificate
for the HTTPS server. `run` serves them on 127.0.0.1 only, runs each case with the build's
ffmpeg and checks what it made with the build's ffprobe. Standard library only.

`--adb`: Android's build (libffmpeg.so, libffprobe.so and their libraries), run on the phone or
emulator adb names, from a folder on it (an installed app's native-library folder) or from a
local folder pushed to it first. The media is pushed too, the servers stay on this computer's
127.0.0.1 and the device reaches them at its own 127.0.0.1 (`adb reverse`). HTTPS is checked as
MDM runs it there: the certificates SSL_CERT_FILE names (crates/tools/src/android.rs).
"""

import argparse
import base64
import http.server
import json
import os
import shlex
import shutil
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path, PurePosixPath

SECONDS = 4


def run(cmd, **kw):
    return subprocess.run([str(c) for c in cmd], capture_output=True, text=True, timeout=300, **kw)


# --- media ---------------------------------------------------------------------------------

def media(args):
    ff = [args.ffmpeg, "-hide_banner", "-loglevel", "error", "-y"]
    out = Path(args.dir)
    (out / "hls").mkdir(parents=True, exist_ok=True)
    video = ["-f", "lavfi", "-i", f"testsrc2=size=320x180:rate=25:duration={SECONDS}"]
    sound = ["-f", "lavfi", "-i", f"sine=frequency=440:sample_rate=48000:duration={SECONDS}"]
    h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "25"]
    made = {
        "h264.mp4": video + h264 + ["-movflags", "+faststart"],
        "hevc.mp4": video + ["-c:v", "libx265", "-pix_fmt", "yuv420p", "-tag:v", "hvc1",
                             "-x265-params", "log-level=error"],
        "av1.mp4": video + ["-c:v", "libaom-av1", "-cpu-used", "8", "-b:v", "200k"],
        "vp9.webm": video + ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8",
                             "-b:v", "300k"],
        "aac.m4a": sound + ["-c:a", "aac", "-b:a", "128k"],
        "opus.webm": sound + ["-c:a", "libopus", "-b:a", "96k"],
        "mp3.mp3": sound + ["-c:a", "libmp3lame", "-b:a", "128k"],
        "vorbis.ogg": sound + ["-c:a", "libvorbis"],
        "av.ts": video + sound + h264 + ["-c:a", "aac", "-f", "mpegts"],
        "cover.jpg": video + ["-frames:v", "1"],
        "cover.png": video + ["-frames:v", "1"],
        "cover-webp.img": video + ["-frames:v", "1", "-c:v", "libwebp", "-f", "webp"],
        "cover-gif.img": video + ["-frames:v", "1", "-f", "gif"],
    }
    for name, a in made.items():
        p = run(ff + a + [out / name])
        if p.returncode:
            sys.exit(f"{name}: {p.stderr}")
    # A live stream's HLS: one-second MPEG-TS pieces, encrypted with AES-128.
    key = bytes(range(16))
    (out / "hls" / "key.bin").write_bytes(key)
    info = out / "keyinfo.txt"
    info.write_text(f"key.bin\n{out / 'hls' / 'key.bin'}\n", encoding="ascii")
    p = run(ff + video + sound + h264 + ["-c:a", "aac", "-f", "hls", "-hls_time", "1",
            "-hls_list_size", "0", "-hls_key_info_file", info,
            "-hls_segment_filename", out / "hls" / "piece%d.ts", out / "hls" / "index.m3u8"])
    info.unlink()
    if p.returncode:
        sys.exit(f"hls: {p.stderr}")
    (out / "sub.vtt").write_text(
        "WEBVTT\n\n00:00:00.500 --> 00:00:01.500\nFirst line\n\n"
        "00:00:02.000 --> 00:00:03.000\nSecond line\n", encoding="utf-8")
    (out / "sub.srt").write_text(
        "1\n00:00:00,500 --> 00:00:01,500\nFirst line\n\n2\n00:00:02,000 --> 00:00:03,000\n"
        "Second line\n", encoding="utf-8")
    (out / "chapters.txt").write_text(
        ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=One\n"
        "[CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=4000\ntitle=Two\n", encoding="utf-8")
    # The HTTPS server's certificate (for 127.0.0.1, two days).
    p = run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
             "-subj", "/CN=127.0.0.1", "-addext", "subjectAltName=IP:127.0.0.1",
             "-keyout", out / "key.pem", "-out", out / "cert.pem"])
    if p.returncode:
        sys.exit(f"certificate: {p.stderr}")
    print(f"media in {out}")


# --- a server on 127.0.0.1, with ranges --------------------------------------------------------

class Files(http.server.SimpleHTTPRequestHandler):
    """The media folder, `Range: bytes=a-b` answered as a site answers it (ffmpeg seeks so)."""

    def log_message(self, *a):
        pass

    def send_head(self):
        path = Path(self.translate_path(self.path))
        rng = self.headers.get("Range", "")
        if not path.is_file() or not rng.startswith("bytes="):
            return super().send_head()
        size = path.stat().st_size
        a, _, b = rng[6:].partition("-")
        start = int(a) if a else max(0, size - int(b))
        end = min(size - 1, int(b)) if a and b else size - 1
        if start >= size:
            self.send_error(416)
            return None
        f = open(path, "rb")
        f.seek(start)
        self.send_response(206)
        self.send_header("Content-Type", self.guess_type(str(path)))
        self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Accept-Ranges", "bytes")
        self.end_headers()
        self.remaining = end - start + 1
        return f

    def copyfile(self, source, outputfile):
        left = getattr(self, "remaining", None)
        if left is None:
            return super().copyfile(source, outputfile)
        while left > 0:
            chunk = source.read(min(left, 1 << 16))
            if not chunk:
                break
            outputfile.write(chunk)
            left -= len(chunk)


def serve(folder, tls=None):
    handler = lambda *a, **kw: Files(*a, directory=str(folder), **kw)  # noqa: E731
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    if tls:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(tls[0], tls[1])
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


# --- the cases ---------------------------------------------------------------------------------

# yt-dlp's whitelist for its ffmpeg (crates/tools/src/proc.rs FFMPEG_PROTOCOLS).
WHITELIST = "file,crypto,data,http,https,tls,tcp,httpproxy"
COVER = ["-c", "copy", "-disposition:v:0", "attached_pic", "-metadata:s:v:0", "title=Album cover",
         "-metadata:s:v:0", "comment=Cover (front)"]


def cases(m, http_url, https_url, tls):
    """(name, ffmpeg's arguments, the output, the codecs it must hold, extra check[, environment]).
    `tls`: the build's TLS, `schannel` (Windows') or `openssl` (Android's)."""
    f = lambda p: f"file:{p}"  # noqa: E731  MDM and yt-dlp name files so
    copy = ["-map", "0", "-dn", "-ignore_unknown", "-c", "copy"]
    merge = ["-c", "copy", "-map", "0:v:0", "-map", "1:a:0"]
    fast = ["-movflags", "+faststart"]
    h264_cut = ["-c:v", "libopenh264", "-pix_fmt", "yuv420p", "-b:v", "1000k", "-maxrate",
                "2000k", "-bufsize", "2000k", "-c:a", "aac", "-b:a", "192k"]
    yield "merge MP4 (H.264 + AAC)", ["-i", f(m / "h264.mp4"), "-i", f(m / "aac.m4a")] + merge + fast, "merged.mp4", ["h264", "aac"], None
    yield "merge WebM (VP9 + Opus)", ["-i", f(m / "vp9.webm"), "-i", f(m / "opus.webm")] + merge, "merged.webm", ["vp9", "opus"], None
    yield "merge MKV (HEVC + Opus)", ["-i", f(m / "hevc.mp4"), "-i", f(m / "opus.webm")] + merge, "merged.mkv", ["hevc", "opus"], None
    yield "merge MP4 (AV1 + Opus)", ["-i", f(m / "av1.mp4"), "-i", f(m / "opus.webm")] + merge + fast, "av1.mp4", ["av1", "opus"], None
    yield "merge MP4 (VP9 + AAC)", ["-i", f(m / "vp9.webm"), "-i", f(m / "aac.m4a")] + merge + fast, "vp9.mp4", ["vp9", "aac"], None
    yield "fix-up: HLS pieces' MPEG-TS into MP4", ["-i", f(m / "av.ts")] + copy + ["-f", "mp4", "-bsf:a", "aac_adtstoasc"] + fast, "fixup.mp4", ["h264", "aac"], None
    yield "fix-up: a DASH M4A", ["-i", f(m / "aac.m4a")] + copy + ["-f", "mp4"] + fast, "fixup.m4a", ["aac"], None
    yield "fix-up: timestamps (setts)", ["-i", "@merged.mp4"] + copy + ["-bsf", "setts=ts=TS-STARTPTS"] + fast, "setts.mp4", ["h264", "aac"], None
    yield "live: MDM's remux of two recordings", ["-nostdin", "-i", f(m / "av.ts"), "-i", f(m / "av.ts"), "-map", "0", "-map", "1", "-dn", "-ignore_unknown", "-c", "copy", "-f", "mp4"], "recording.mp4", ["h264", "aac", "h264", "aac"], None
    yield "live: encrypted HLS over HTTP into MPEG-TS", ["-protocol_whitelist", WHITELIST, "-i", f"{http_url}/hls/index.m3u8", "-c", "copy", "-f", "mpegts"], "live.ts", ["h264", "aac"], ("duration", SECONDS)
    # HTTPS through Windows' own Schannel, or Android's OpenSSL. ffmpeg checks a site's
    # certificate against the trusted ones; the test server's is self-signed, so that one check
    # is off here (an HLS stream's pieces wouldn't pass it on: a file then).
    yield "part: quick cut over HTTPS (MP4)", ["-protocol_whitelist", WHITELIST, "-tls_verify", "0", "-ss", "1", "-t", "2", "-i", f"{https_url}/h264.mp4", "-c", "copy", "-map", "0", "-f", "mp4"], "quick-https.mp4", ["h264"], None
    yield "part: a certificate the system doesn't trust is refused", ["-protocol_whitelist", WHITELIST, "-i", f"{https_url}/h264.mp4", "-c", "copy", "-f", "mp4"], "refused.mp4", "refused", None
    if tls == "openssl":
        # Android: the certificates MDM names in SSL_CERT_FILE are trusted (here the test
        # server's own), and a live stream's HLS over HTTPS plays with every check on.
        trust = {"SSL_CERT_FILE": str(m / "cert.pem")}
        yield "live: encrypted HLS over HTTPS, its certificate trusted (SSL_CERT_FILE)", ["-protocol_whitelist", WHITELIST, "-i", f"{https_url}/hls/index.m3u8", "-c", "copy", "-f", "mpegts"], "live-https.ts", ["h264", "aac"], ("duration", SECONDS), trust
    yield "part: quick cut over HTTP (MP4)", ["-protocol_whitelist", WHITELIST, "-ss", "1", "-t", "2", "-i", f"{http_url}/h264.mp4", "-c", "copy", "-map", "0", "-f", "mp4"] + fast, "quick.mp4", ["h264"], None
    yield "part: quick cut over HTTP (WebM)", ["-protocol_whitelist", WHITELIST, "-ss", "1", "-t", "2", "-i", f"{http_url}/vp9.webm", "-c", "copy", "-map", "0", "-f", "webm"], "quick.webm", ["vp9"], None
    yield "part: exact cut, H.264 + AAC into MP4", ["-ss", "1", "-to", "3", "-i", "@merged.mp4"] + h264_cut, "exact.mp4", ["h264", "aac"], ("duration", 2)
    yield "part: exact cut of AV1 into MP4", ["-ss", "1", "-to", "3", "-i", "@av1.mp4"] + h264_cut, "exact-av1.mp4", ["h264", "aac"], ("duration", 2)
    yield "part: exact cut of HEVC into MP4", ["-ss", "1", "-to", "3", "-i", "@merged.mkv"] + h264_cut, "exact-hevc.mp4", ["h264", "aac"], ("duration", 2)
    yield "part: exact cut, VP9 + Opus into WebM", ["-ss", "1", "-to", "3", "-i", "@merged.webm", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-crf", "28", "-b:v", "0", "-c:a", "libopus", "-b:a", "192k"], "exact.webm", ["vp9", "opus"], ("duration", 2)
    yield "part: exact cut, MPEG-4 fallback", ["-ss", "1", "-to", "3", "-i", f(m / "h264.mp4"), "-c:v", "mpeg4", "-q:v", "2", "-pix_fmt", "yuv420p"], "exact-mpeg4.mp4", ["mpeg4"], None
    yield "part: exact cut of an MP3", ["-ss", "1", "-to", "3", "-i", f(m / "mp3.mp3"), "-c:a", "libmp3lame", "-q:a", "2"], "exact.mp3", ["mp3"], None
    yield "part: exact cut of a sound into M4A", ["-ss", "1", "-to", "3", "-i", f(m / "opus.webm"), "-vn", "-c:a", "aac", "-b:a", "192k", "-f", "ipod"], "exact.m4a", ["aac"], None
    # As yt-dlp runs them (ExtractAudio, `yt-dlp -v`): its own `-movflags +faststart` too.
    for rate in ("320", "256", "192", "128"):
        yield f"audio: MP3 {rate} kbit/s", ["-i", f(m / "aac.m4a"), "-vn", "-acodec", "libmp3lame", "-b:a", f"{rate}.0k"] + fast, f"audio-{rate}.mp3", ["mp3"], None
    yield "audio: MP3 best variable (from Opus)", ["-i", f(m / "opus.webm"), "-vn", "-acodec", "libmp3lame", "-q:a", "0.0"] + fast, "audio-v0.mp3", ["mp3"], None
    yield "audio: MP3 from Vorbis", ["-i", f(m / "vorbis.ogg"), "-vn", "-acodec", "libmp3lame", "-b:a", "192.0k"] + fast, "audio-vorbis.mp3", ["mp3"], None
    yield "audio: Opus from AAC", ["-i", f(m / "aac.m4a"), "-vn", "-acodec", "libopus"] + fast, "audio.opus", ["opus"], None
    yield "audio: Opus as it is (copied)", ["-i", f(m / "opus.webm"), "-vn", "-acodec", "copy"] + fast, "audio-copy.opus", ["opus"], None
    yield "audio: FLAC", ["-i", f(m / "opus.webm"), "-vn", "-acodec", "flac"] + fast, "audio.flac", ["flac"], None
    yield "audio: the M4A as it is", ["-i", f(m / "aac.m4a"), "-vn", "-acodec", "copy", "-f", "ipod"] + fast, "audio.m4a", ["aac"], None
    yield "subtitles: WebVTT to SRT", ["-i", f(m / "sub.vtt"), "-f", "srt"], "sub.srt", None, ("text", "Second line")
    yield "subtitles: into an MP4 (mov_text)", ["-i", "@merged.mp4", "-i", f(m / "sub.srt"), "-map", "0", "-dn", "-ignore_unknown", "-c", "copy", "-c:s", "mov_text", "-map", "-0:s", "-map", "1:0", "-metadata:s:s:0", "language=eng"] + fast, "subs.mp4", ["h264", "aac", "mov_text"], None
    yield "subtitles: into an MKV", ["-i", "@merged.mkv", "-i", f(m / "sub.srt"), "-map", "0", "-dn", "-ignore_unknown", "-c", "copy", "-map", "-0:s", "-map", "1:0", "-metadata:s:s:0", "language=eng"], "subs.mkv", ["hevc", "opus", "subrip"], None
    # An MP4's chapters are a text track of their own as well (ffprobe: bin_data).
    yield "chapters: written into an MP4", ["-i", "@merged.mp4", "-i", f(m / "chapters.txt"), "-map_metadata", "1", "-map_chapters", "1"] + copy + fast, "chapters.mp4", ["h264", "aac", "bin_data"], ("chapters", 2)
    yield "chapters: written into a WebM", ["-i", "@merged.webm", "-i", f(m / "chapters.txt"), "-map_metadata", "1", "-map_chapters", "1"] + copy, "chapters.webm", ["vp9", "opus"], ("chapters", 2)
    yield "chapters: split (first chapter)", ["-ss", "0", "-t", "2", "-i", "@chapters.mp4", "-map", "0", "-dn", "-ignore_unknown", "-c", "copy", "-map_chapters", "-1"] + fast, "chapter-01.mp4", ["h264", "aac"], None
    yield "cover: a JPEG into an MP3", ["-nostdin", "-i", "@audio-320.mp3", "-i", f(m / "cover.jpg"), "-map", "0:a", "-map", "1:0"] + COVER + ["-id3v2_version", "3"], "cover.mp3", ["mp3", "mjpeg"], None
    yield "cover: a PNG into an M4A", ["-nostdin", "-i", "@audio.m4a", "-i", f(m / "cover.png"), "-map", "0:a", "-map", "1:0"] + COVER, "cover.m4a", ["aac", "png"], None
    yield "cover: a JPEG into a FLAC", ["-nostdin", "-i", "@audio.flac", "-i", f(m / "cover.jpg"), "-map", "0:a", "-map", "1:0"] + COVER, "cover.flac", ["flac", "mjpeg"], None
    yield "cover: a WebP made a JPEG", ["-nostdin", "-i", f(m / "cover-webp.img"), "-frames:v", "1", "-q:v", "2", "-c:v", "mjpeg", "-f", "image2"], "webp.jpg", ["mjpeg"], None
    yield "cover: a GIF made a JPEG", ["-nostdin", "-i", f(m / "cover-gif.img"), "-frames:v", "1", "-q:v", "2", "-c:v", "mjpeg", "-f", "image2"], "gif.jpg", ["mjpeg"], None
    # ffmpeg reads Opus's picture comment back as the file's picture.
    yield "cover: Opus's picture comment", ["-nostdin", "-i", "@audio.opus", "-f", "ffmetadata", "-i", "@cover-opus.txt", "-map", "0:a", "-map_metadata", "1", "-c", "copy"], "cover.opus", ["opus", "mjpeg"], None


def opus_picture(jpeg):
    """cover.rs' ffmetadata for an Opus file's picture (a FLAC picture block, base64)."""
    block = struct.pack(">II", 3, len("image/jpeg")) + b"image/jpeg" + struct.pack(">I", 0)
    block += struct.pack(">IIIII", 0, 0, 0, 0, len(jpeg)) + jpeg
    return ";FFMETADATA1\nMETADATA_BLOCK_PICTURE=" + base64.b64encode(block).decode() + "\n"


def probe(dev, path):
    p = dev.run([dev.ffprobe, "-v", "error", "-show_entries",
                 "format=duration:stream=codec_type,codec_name,duration",
                 "-show_chapters", "-of", "json", f"file:{path}"])
    if p.returncode:
        raise AssertionError(f"ffprobe: {p.stderr.strip()}")
    return json.loads(p.stdout)


class Here:
    """The build on this computer: its programs, the media and the work folder as they are."""

    def __init__(self, args):
        bindir = Path(args.bin).resolve()
        exe = ".exe" if os.name == "nt" else ""
        self.ffmpeg, self.ffprobe = bindir / f"ffmpeg{exe}", bindir / f"ffprobe{exe}"
        self.media = Path(args.media).resolve()
        self.keep = bool(args.work)
        self.work = Path(args.work or tempfile.mkdtemp(prefix="mdm-ffmpeg-test-")).resolve()
        self.work.mkdir(parents=True, exist_ok=True)

    def serving(self, port):
        pass

    def run(self, cmd, env=None):
        return run(cmd, env={**os.environ, **env} if env else None)

    def put(self, name, text):
        (self.work / name).write_text(text, encoding="ascii")

    def size(self, path):
        return path.stat().st_size if path.is_file() else 0

    def text(self, path):
        return path.read_text(encoding="utf-8")

    def close(self):
        if not self.keep:
            shutil.rmtree(self.work, ignore_errors=True)


class Device(Here):
    """Android's build on the device adb names: run there with its libraries beside it, the
    media and the work folder there, the servers here reached through `adb reverse`."""

    ROOT = PurePosixPath("/data/local/tmp/mdm-ffmpeg-test")

    def __init__(self, args):
        self.adb = ["adb", "-s", args.adb]
        self.ports = []
        self.adb_run(["shell", f"rm -rf {self.ROOT} && mkdir -p {self.ROOT}/work"], check=True)
        if Path(args.bin).is_dir():
            # A local folder (the zip's lib/<abi>): pushed, and made runnable.
            self.bin = self.ROOT / "bin"
            self.adb_run(["push", str(Path(args.bin)) + "/.", str(self.bin)], check=True)
            self.adb_run(["shell", f"chmod 755 {self.bin}/*.so"], check=True)
        else:
            self.bin = PurePosixPath(args.bin)
        self.ffmpeg, self.ffprobe = self.bin / "libffmpeg.so", self.bin / "libffprobe.so"
        self.local_media = Path(args.media).resolve()
        self.media = self.ROOT / "media"
        self.adb_run(["push", str(self.local_media) + "/.", str(self.media)], check=True)
        self.work = PurePosixPath(args.work) if args.work else self.ROOT / "work"
        self.keep = bool(args.work)
        self.adb_run(["shell", f"mkdir -p {shlex.quote(str(self.work))}"], check=True)

    def adb_run(self, args, check=False):
        p = subprocess.run(self.adb + args, capture_output=True, text=True, timeout=300)
        if check and p.returncode:
            sys.exit(f"adb {' '.join(args[:2])}: {p.stderr.strip() or p.stdout.strip()}")
        return p

    def serving(self, port):
        self.adb_run(["reverse", f"tcp:{port}", f"tcp:{port}"], check=True)
        self.ports.append(port)

    def run(self, cmd, env=None):
        env = {"LD_LIBRARY_PATH": str(self.bin), **(env or {})}
        line = " ".join(f"{k}={shlex.quote(v)}" for k, v in env.items())
        line += " " + " ".join(shlex.quote(str(c)) for c in cmd)
        return subprocess.run(self.adb + ["shell", line], capture_output=True, text=True, timeout=300)

    def put(self, name, text):
        with tempfile.TemporaryDirectory() as tmp:
            local = Path(tmp) / name
            local.write_text(text, encoding="ascii")
            self.adb_run(["push", str(local), str(self.work / name)], check=True)

    def size(self, path):
        p = self.adb_run(["shell", f"stat -c %s {shlex.quote(str(path))}"])
        return int(p.stdout.strip()) if p.returncode == 0 and p.stdout.strip().isdigit() else 0

    def text(self, path):
        return self.adb_run(["shell", f"cat {shlex.quote(str(path))}"]).stdout

    def close(self):
        for port in self.ports:
            self.adb_run(["reverse", "--remove", f"tcp:{port}"])
        self.adb_run(["shell", f"rm -rf {self.ROOT}"])


def run_cases(args):
    dev = Device(args) if args.adb else Here(args)
    m, work = dev.media, dev.work
    host_media = getattr(dev, "local_media", m)
    dev.put("cover-opus.txt", opus_picture((host_media / "cover.jpg").read_bytes()))
    plain = serve(host_media)
    tls_server = serve(host_media, (host_media / "cert.pem", host_media / "key.pem"))
    for server in (plain, tls_server):
        dev.serving(server.server_address[1])
    http_url = f"http://127.0.0.1:{plain.server_address[1]}"
    https_url = f"https://127.0.0.1:{tls_server.server_address[1]}"
    built = dev.run([dev.ffmpeg, "-hide_banner", "-buildconf"]).stdout
    tls = "openssl" if "--enable-openssl" in built else "schannel"
    print(f"ffmpeg: {dev.ffmpeg} (TLS: {tls})")
    failed = []
    # What MDM and yt-dlp look for in the build.
    lists = {
        "-encoders": ["libopenh264", "libvpx-vp9", "mpeg4", "aac", "libopus", "libmp3lame", "flac", "mjpeg", "mov_text", "subrip"],
        "-decoders": ["h264", "hevc", "vp9", "libdav1d", "aac", "opus", "mp3float", "webp"],
        "-protocols": ["file", "http", "https", "tls", "crypto", "data", "ftp", "rtmp"],
        "-bsfs": ["aac_adtstoasc", "setts"],
    }
    for flag, names in lists.items():
        out = dev.run([dev.ffmpeg, "-hide_banner", flag]).stdout
        words = {w for line in out.splitlines() for w in line.split()}
        missing = [n for n in names if n not in words]
        print(f"{'ok  ' if not missing else 'FAIL'} ffmpeg {flag}" + (f": no {', '.join(missing)}" if missing else ""))
        if missing:
            failed.append(flag)
    # The refusal of a certificate, in the TLS library's own words, not a missing protocol.
    refusal = "security context" if tls == "schannel" else "certificate verify failed"
    for name, ffargs, output, codecs, extra, *env in cases(m, http_url, https_url, tls):
        dest = work / output
        ffargs = [f"file:{work / a[1:]}" if a.startswith("@") else a for a in ffargs]
        started = time.monotonic()
        p = dev.run([dev.ffmpeg, "-hide_banner", "-loglevel", "error", "-y"] + ffargs + [f"file:{dest}"],
                    env=env[0] if env else None)
        took = time.monotonic() - started
        why = None
        try:
            if codecs == "refused":
                if p.returncode == 0 or refusal not in p.stderr:
                    raise AssertionError(f"not refused for its certificate: {p.stderr.strip()[-300:]}")
                extra = ("refused",)
            elif p.returncode:
                raise AssertionError(f"ffmpeg ended with {p.returncode}: {p.stderr.strip()[-600:]}")
            if extra == ("refused",):
                pass
            elif dev.size(dest) == 0:
                raise AssertionError("no file")
            elif extra and extra[0] == "text":
                if extra[1] not in dev.text(dest):
                    raise AssertionError(f"no {extra[1]!r} in it")
            else:
                info = probe(dev, dest)
                got = [s.get("codec_name") for s in info.get("streams", [])]
                if codecs is not None and got != codecs:
                    raise AssertionError(f"streams {got}, wanted {codecs}")
                if extra and extra[0] == "duration":
                    d = float(info["format"]["duration"])
                    if abs(d - extra[1]) > 1.0:
                        raise AssertionError(f"plays {d:.2f} s, wanted about {extra[1]}")
                if extra and extra[0] == "chapters" and len(info.get("chapters", [])) != extra[1]:
                    raise AssertionError(f"{len(info.get('chapters', []))} chapters, wanted {extra[1]}")
        except AssertionError as e:
            why = str(e)
        print(f"{'ok  ' if not why else 'FAIL'} {name} ({took:.1f} s)" + (f": {why}" if why else ""))
        if why:
            failed.append(name)
    # MDM's recording check (video.rs `probed`): durations as JSON.
    p = dev.run([dev.ffprobe, "-v", "warning", "-show_entries", "format=duration:stream=codec_type,duration",
                 "-of", "json", f"file:{work / 'recording.mp4'}"])
    plays = json.loads(p.stdout or "{}").get("format", {}).get("duration") if p.returncode == 0 else None
    print(f"{'ok  ' if plays else 'FAIL'} ffprobe: a recording's length ({plays} s)")
    if not plays:
        failed.append("ffprobe")
    plain.shutdown()
    tls_server.shutdown()
    dev.close()
    if failed:
        sys.exit(f"{len(failed)} failed: {', '.join(failed)}")
    print("all passed")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("media")
    a.add_argument("ffmpeg")
    a.add_argument("dir")
    a.set_defaults(go=media)
    r = sub.add_parser("run")
    r.add_argument("bin")
    r.add_argument("media")
    r.add_argument("--work")
    r.add_argument("--adb", metavar="SERIAL", help="run Android's build on this adb device")
    r.set_defaults(go=run_cases)
    args = p.parse_args()
    args.go(args)


if __name__ == "__main__":
    main()
