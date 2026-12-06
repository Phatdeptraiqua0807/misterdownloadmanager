"""Makes the DASH parity corpus (crates/tools/src/manifest/dash.rs,
`streams_are_read_as_yt_dlp_lists_them`): yt-dlp's own answers for static MPD manifests served
on this computer only. See README.md beside it.

    python -I capture.py --ytdlp <yt-dlp 2026.10.26> [--out DIR]

For each case it serves the manifest on 127.0.0.1:<port>, runs
`yt-dlp --ignore-config --no-update --proxy "" -J --no-playlist <address>`, and writes into
`<out>/<case>/`: `manifest.mpd` (the manifest as served) and `ytdlp.json` (its answer trimmed to
what `resolve::parse` reads). Nothing is asked of any other host.
"""

import argparse
import json
import os
import subprocess
import sys
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

YTDLP_VERSION = '2026.10.26'

STREAMS = {
    '/basic.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT1M30S">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4" segmentAlignment="true">\n'
        '      <Representation id="v720" bandwidth="2500000" width="1280" height="720" frameRate="30" codecs="avc1.4d401f">\n'
        '        <SegmentTemplate initialization="init-v720.m4s" media="seg-v720-$Number$.m4s" duration="4" timescale="1" startNumber="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="v360" bandwidth="800000" width="640" height="360" frameRate="30000/1001" codecs="avc1.42e01e">\n'
        '        <SegmentTemplate initialization="init-v360.m4s" media="seg-v360-$Number$.m4s" duration="4" timescale="1" startNumber="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4" lang="en">\n'
        '      <Representation id="a128" bandwidth="128000" codecs="mp4a.40.2" audioSamplingRate="48000">\n'
        '        <SegmentTemplate initialization="init-a128.m4s" media="seg-a128-$Number$.m4s" duration="4" timescale="1" startNumber="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="text/vtt" lang="de">\n'
        '      <Representation id="sub_de" bandwidth="1000">\n'
        '        <BaseURL>sub_de.vtt</BaseURL>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/webm.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT45.5S">\n'
        '  <Period>\n'
        '    <AdaptationSet contentType="video" mimeType="video/webm">\n'
        '      <Representation id="248" bandwidth="1800000" width="1920" height="1080" frameRate="60" codecs="vp9">\n'
        '        <SegmentTemplate initialization="init-248.webm" media="seg-248-$Number$.webm" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="244" bandwidth="900000" width="854" height="480" frameRate="30" codecs="vp9">\n'
        '        <SegmentTemplate initialization="init-244.webm" media="seg-244-$Number$.webm" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet contentType="audio" mimeType="audio/webm" lang="en">\n'
        '      <Representation id="251" bandwidth="160000" codecs="opus">\n'
        '        <SegmentTemplate initialization="init-251.webm" media="seg-251-$Number$.webm" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet contentType="audio" mimeType="audio/mp4" lang="en">\n'
        '      <Representation id="140" bandwidth="128000" codecs="mp4a.40.2">\n'
        '        <SegmentTemplate initialization="init-140.m4a" media="seg-140-$Number$.m4a" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/timeline.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4" width="1280" height="720" frameRate="25">\n'
        '      <SegmentTemplate initialization="init-$RepresentationID$.m4s" media="seg-$RepresentationID$-$Time$.m4s" timescale="1000">\n'
        '        <SegmentTimeline>\n'
        '          <S t="0" d="4000" r="4"/>\n'
        '          <S d="2000"/>\n'
        '        </SegmentTimeline>\n'
        '      </SegmentTemplate>\n'
        '      <Representation id="v1" bandwidth="2500000" codecs="avc1.4d401f"/>\n'
        '      <Representation id="v2" bandwidth="1200000" width="854" height="480" codecs="avc1.4d401e"/>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4" codecs="mp4a.40.2">\n'
        '      <SegmentTemplate initialization="init-$RepresentationID$.m4s" media="seg-$RepresentationID$-$Time$.m4s" timescale="1000">\n'
        '        <SegmentTimeline>\n'
        '          <S t="0" d="4000" r="4"/>\n'
        '          <S d="2000"/>\n'
        '        </SegmentTimeline>\n'
        '      </SegmentTemplate>\n'
        '      <Representation id="a1" bandwidth="128000"/>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/content_length.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" xmlns:yt="http://youtube.com/yt/2012/10/10" type="static" mediaPresentationDuration="PT60S">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4">\n'
        '      <Representation id="137" bandwidth="3000000" width="1920" height="1080" codecs="avc1.640028">\n'
        '        <BaseURL yt:contentLength="22500000">v1080.mp4</BaseURL>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4" lang="und">\n'
        '      <Representation id="140" bandwidth="128000" codecs="mp4a.40.2">\n'
        '        <BaseURL yt:contentLength="960000">a128.m4a</BaseURL>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/muxed.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4">\n'
        '      <Representation id="av720" bandwidth="2200000" width="1280" height="720" codecs="avc1.4d401f,mp4a.40.2">\n'
        '        <SegmentTemplate media="av-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="av360" bandwidth="700000" width="640" height="360" codecs="avc1.42e01e,mp4a.40.2">\n'
        '        <SegmentTemplate media="av360-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/dup_ids.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4">\n'
        '      <Representation id="mp4" bandwidth="2000000" width="1280" height="720" codecs="avc1.4d401f">\n'
        '        <SegmentTemplate media="v1-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="webm" bandwidth="1000000" width="640" height="360" codecs="avc1.42e01e">\n'
        '        <SegmentTemplate media="v2-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="dup" bandwidth="1500000" width="854" height="480" codecs="avc1.4d401e">\n'
        '        <SegmentTemplate media="v3-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="dup" bandwidth="1600000" width="854" height="480" codecs="avc1.4d401f">\n'
        '        <SegmentTemplate media="v4-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4">\n'
        '      <Representation id="m4a" bandwidth="128000" codecs="mp4a.40.2">\n'
        '        <SegmentTemplate media="a1-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/my clip.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4">\n'
        '      <Representation id="v720" bandwidth="1800000" width="720" height="1280" codecs="avc1.4d401f">\n'
        '        <SegmentTemplate media="v720-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '      <Representation id="v360" bandwidth="700000" width="360" height="640" codecs="avc1.42e01e">\n'
        '        <SegmentTemplate media="v360-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4">\n'
        '      <Representation id="a96" bandwidth="96000" codecs="mp4a.40.2">\n'
        '        <SegmentTemplate media="a96-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
    '/multilang.mpd': (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT120S">\n'
        '  <Period>\n'
        '    <AdaptationSet mimeType="video/mp4">\n'
        '      <Representation id="v1" bandwidth="2000000" width="1280" height="720" codecs="avc1.4d401f">\n'
        '        <SegmentTemplate media="v-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4" lang="en">\n'
        '      <Representation id="a_en" bandwidth="128000" codecs="mp4a.40.2">\n'
        '        <SegmentTemplate media="aen-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="audio/mp4" lang="de">\n'
        '      <Representation id="a_de" bandwidth="128000" codecs="mp4a.40.2">\n'
        '        <SegmentTemplate media="ade-$Number$.m4s" duration="4" timescale="1"/>\n'
        '      </Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="text/vtt" lang="de">\n'
        '      <Representation id="sub_de" bandwidth="1000"><BaseURL>s/de.vtt</BaseURL></Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="text/vtt" lang="fr">\n'
        '      <Representation id="sub_fr" bandwidth="1000"><BaseURL>s/fr.vtt</BaseURL></Representation>\n'
        '    </AdaptationSet>\n'
        '    <AdaptationSet mimeType="text/vtt">\n'
        '      <Representation id="sub_und" bandwidth="1000"><BaseURL>s/und.vtt</BaseURL></Representation>\n'
        '    </AdaptationSet>\n'
        '  </Period>\n'
        '</MPD>\n'
    ),
}

CASES = [
    ('basic', '/basic.mpd', '/basic.mpd'),
    ('webm', '/webm.mpd', '/webm.mpd'),
    ('timeline', '/timeline.mpd', '/timeline.mpd'),
    ('content_length', '/content_length.mpd', '/content_length.mpd'),
    ('muxed', '/muxed.mpd', '/muxed.mpd'),
    ('dup_ids', '/dup_ids.mpd', '/dup_ids.mpd'),
    ('portrait', '/my%20clip.mpd', '/my clip.mpd'),
    ('multilang', '/multilang.mpd', '/multilang.mpd'),
    ('redirect', '/redirect/basic.mpd', '/basic.mpd'),
]

TOP = ['title', 'duration', 'direct', 'language', 'format_id']
SUBS = ['subtitles', 'automatic_captions']
FORMAT = [
    'format_id', 'ext', 'width', 'height', 'fps', 'vcodec', 'acodec',
    'filesize', 'filesize_approx', 'tbr', 'protocol', 'language', 'dynamic_range',
]


def trim(info):
    out = {k: info[k] for k in TOP if k in info}
    for k in SUBS:
        if info.get(k) is not None:
            out[k] = {
                lang: [({'name': s['name']} if 'name' in s else {}) for s in subs]
                for lang, subs in info[k].items()
            }
    out['formats'] = [{k: f[k] for k in FORMAT if k in f} for f in info['formats']]
    return json.dumps(out, indent=1, ensure_ascii=False) + '\n'


class Streams(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urllib.parse.unquote(urllib.parse.urlsplit(self.path).path)
        if path.startswith('/redirect/'):
            target = '/' + path[len('/redirect/'):]
            self.send_response(302)
            self.send_header('Location', target)
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        body = STREAMS.get(path)
        if body is None:
            self.send_error(404)
            return
        data = body.encode('utf-8')
        self.send_response(200)
        self.send_header('Content-Type', 'application/dash+xml')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('--ytdlp', required=True, help='yt-dlp ' + YTDLP_VERSION)
    ap.add_argument('--port', type=int, default=8095, help='local port for MPD streams')
    ap.add_argument('--out', default=os.path.dirname(os.path.abspath(__file__)))
    a = ap.parse_args()
    version = subprocess.run([a.ytdlp, '--version'], capture_output=True, text=True).stdout.strip()
    if version != YTDLP_VERSION:
        print(f'note: yt-dlp {version}, the corpus is {YTDLP_VERSION}', file=sys.stderr)
    server = ThreadingHTTPServer(('127.0.0.1', a.port), Streams)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{a.port}'
    try:
        for case, ask_path, mpd_key in CASES:
            address = base + ask_path
            cmd = [a.ytdlp, '--ignore-config', '--no-update', '--proxy', '', '-J', '--no-playlist', address]
            answer = subprocess.run(cmd, capture_output=True, timeout=120, check=True).stdout
            info = json.loads(answer)
            folder = os.path.join(a.out, case)
            os.makedirs(folder, exist_ok=True)
            with open(os.path.join(folder, 'manifest.mpd'), 'w', encoding='utf-8', newline='\n') as f:
                f.write(STREAMS[mpd_key])
            with open(os.path.join(folder, 'ytdlp.json'), 'w', encoding='utf-8', newline='\n') as f:
                f.write(trim(info))
            print(f'{case}: {address} -> {len(info["formats"])} formats')
    finally:
        server.shutdown()


if __name__ == '__main__':
    main()
