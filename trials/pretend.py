"""The pretend server of the trials, and the film it has: windows/film.mkv, whatever is played."""

import json
import pathlib
import subprocess
import sys
import time
import urllib.request

SERVER, FILMS = "127.0.0.1:8097", 8098
# As long as the film is, 90 s: one that ends sooner than the server says is a connection that broke.
LENGTH = 900_000_000
here = pathlib.Path(__file__).resolve().parent / "windows"


def ask(path, body=None, **headers):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(f"http://{SERVER}{path}", data, {"Content-Type": "application/json", **headers})
    return urllib.request.urlopen(request, timeout=10).read()


def stream(number, kind, codec, title, **more):
    return {"Index": number, "Type": kind, "Codec": codec, "DisplayTitle": title, **more}


def every_film_is_ours():
    begun = json.loads(ask("/UserItems/Resume?userId=x", **{"X-Emby-Token": "t"}))
    # They go on at 10 s: the film is shorter than what the server says was seen of them.
    for item in begun["Items"]:
        item["UserData"]["PlaybackPositionTicks"] = 100_000_000
        item["RunTimeTicks"] = LENGTH
    ask("/fake/rule", {"path": "/UserItems/Resume", "json": begun})
    for item in {i["Id"] for i in begun["Items"]}:
        source = {
            "Id": item, "Protocol": "Http", "IsRemote": True, "Path": f"http://127.0.0.1:{FILMS}/film.mkv", "Container": "mkv", "Name": "Film",
            "RunTimeTicks": LENGTH, "SupportsDirectPlay": True, "SupportsDirectStream": True, "SupportsTranscoding": True, "Bitrate": 1000000,
            "DefaultAudioStreamIndex": 1, "DefaultSubtitleStreamIndex": 2,
            "MediaStreams": [
                stream(0, "Video", "h264", "720p H264", RealFrameRate=24.0, Width=1280, Height=720),
                stream(1, "Audio", "aac", "English", IsDefault=True),
                # (Its lines bring their readings themselves, so they show without a dictionary.)
                stream(2, "Subtitle", "subrip", "Japanese - SUBRIP", Language="jpn", IsTextSubtitleStream=True),
            ],
        }
        ask("/fake/rule", {"path": f"/Items/{item}/PlaybackInfo", "json": {"MediaSources": [source], "PlaySessionId": "s"}})


def start(server, log):
    """Both programs, for whoever ends them."""
    fake = subprocess.Popen([server, "8097"], stderr=open(log, "w"))
    films = subprocess.Popen([sys.executable, here / "ranges.py", here, str(FILMS)])
    time.sleep(1.5)
    every_film_is_ours()
    return [fake, films]


def settle(profile):
    """A profile for esseFiN that asks nothing at the first start, and what its environment has to say."""
    (profile / "data" / "mpv").mkdir(parents=True, exist_ok=True)
    (profile / "storage.json").write_text('{"sections": {"webclient": {"essefin-theme": "dark", "essefin-welcomed": "true"}}, "version": 7}')
    (profile / "data" / "mpv" / "mpv.conf").write_text("ao=null\n")
    asks = {"ESSEFIN_PROFILE": str(profile), "ESSEFIN_NO_SEARCH": "1", "JELLYFIN_DISABLE_UPDATE_CHECK": "1", "ESSEFIN_WINDOW": "1280x720"}
    return {**asks, "RUST_LOG": "info", "RUST_BACKTRACE": "1"}
