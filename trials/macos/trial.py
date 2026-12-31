"""Runs esseFiN on a Mac that nobody uses, with a pretend server, and takes pictures.

    python3 trial.py PROGRAM FAKE_SERVER HAND PICTURES [STARTS]

PROGRAM is the program alone or the application (….app). HAND is made from hand.swift. After the
first time it starts the program and a film again, until there were so many STARTS. It fails if a
picture shows no film where one plays.
"""

import os
import pathlib
import signal
import subprocess
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import pretend

program, server, hand, pictures = (pathlib.Path(a).resolve() for a in sys.argv[1:5])
starts = int(sys.argv[5]) if len(sys.argv) > 5 else 1
pictures.mkdir(parents=True, exist_ok=True)
ENTER, ESCAPE = "36", "53"
app = number = 0
black = []


def do(*words):
    return subprocess.run([hand, *map(str, words)], check=True, capture_output=True, text=True, timeout=20).stdout


def launch(log):
    """Starts it as the system does when somebody opens it."""
    global app
    if program.suffix == ".app":
        told = [word for name, value in asks.items() for word in ("--env", f"{name}={value}")]
        subprocess.run(["open", "-n", "--stderr", log, *told, program], check=True, timeout=60)
        time.sleep(3)
        app = int(subprocess.run(["pgrep", "-n", "-f", f"{program}/Contents/MacOS/"], check=True, capture_output=True, text=True).stdout)
    else:
        app = subprocess.Popen([program], env={**os.environ, **asks}, stderr=open(log, "w")).pid


def runs():
    state = subprocess.run(["ps", "-o", "stat=", "-p", str(app)], capture_output=True, text=True).stdout.strip()
    return bool(state) and not state.startswith("Z")


def end():
    if app and runs():
        os.kill(app, signal.SIGTERM)
        time.sleep(1.5)


def windows(of=None):
    """Number, layer, x, y, width and height of each, the largest first."""
    found = [tuple(map(int, line.split())) for line in do("windows", of or app).splitlines()]
    return sorted(found, key=lambda w: -w[4] * w[5])


def picture(name, film=None):
    """`film`: which window one plays in, by its place in `windows`. The film is bright everywhere."""
    global number
    number += 1
    file = pictures / f"{number:02}-{name}.png"
    subprocess.run(["screencapture", "-x", file], check=True, timeout=20)
    there = windows()
    said = "still runs" if runs() else "ENDED"
    if film is not None:
        _, _, x, y, w, h = there[film]
        places = [place for part in (3, 5, 7) for place in (x + w * part // 10, y + h * 3 // 10)]
        shows = [int(one) for one in do("bright", file, *places).split()]
        if min(shows) < 60:
            black.append(file.name)
            said += f", NO FILM {shows}"
    print(number, name, there, said, flush=True)


def at(x, y):
    """This place of the largest window, on the screen."""
    _, _, left, top, _, _ = windows()[0]
    return left + x, top + y


def refuse():
    """Answers the system's question whether esseFiN may look for servers in the network: it need not."""
    asking = subprocess.run(["pgrep", "-x", "UserNotificationCenter"], capture_output=True, text=True).stdout.split()
    for _, _, x, y, _, h in [w for one in asking for w in windows(one)]:
        print("a question of the system", (x, y, h), flush=True)
        do("click", x + 70, y + h - 30)
        time.sleep(1)


def corner(width, height):
    """Takes the window at its corner and makes it as large as this."""
    _, _, x, y, w, h = windows()[0]
    do("drag", x + w - 2, y + h - 2, x + width - 2, y + height - 2)
    time.sleep(1.5)


def play():
    """The film that somebody has begun: Resume."""
    do("click", *at(353, 380))
    time.sleep(6)


def everything():
    picture("film", 0)
    time.sleep(1)
    picture("film-later", 0)
    do("move", *at(600, 300))
    time.sleep(0.5)
    picture("controls", 0)
    corner(1000, 640)
    picture("smaller", 0)
    do("type", " ")
    time.sleep(1)
    corner(1400, 800)
    picture("larger-while-paused", 0)
    do("type", " ")
    time.sleep(1)
    do("type", "f")
    time.sleep(3)
    picture("fullscreen", 0)
    do("type", "f")
    time.sleep(3)
    picture("window-again", 0)
    do("type", "p")
    time.sleep(3)
    picture("small-player", -1)
    # (The small one has no keys until somebody goes there.)
    _, _, x, y, w, _ = windows()[-1]
    do("click", x + w // 2, y + 12)
    time.sleep(0.5)
    do("type", "p")
    time.sleep(3)
    picture("back-again", 0)
    do("key", ESCAPE)
    time.sleep(2)
    picture("after-the-film")


asks = pretend.settle(pathlib.Path("out").resolve() / f"profile-{pictures.name}")
servers = pretend.start(server, pictures / "server.log")
try:
    print("the screen:", do("screen").strip(), flush=True)
    launch(pictures / "app.log")
    time.sleep(8)
    picture("start")
    refuse()
    do("click", *at(500, 307))
    do("type", pretend.SERVER)
    do("key", ENTER)
    time.sleep(2)
    picture("server")
    do("click", *at(660, 532))
    do("type", "demo")
    do("key", ENTER)
    time.sleep(4)
    picture("home")
    play()
    everything()
    # Each start is another chance for what goes wrong only sometimes.
    for start in range(2, starts + 1):
        end()
        launch(pictures / f"app-{start}.log")
        time.sleep(4)
        play()
        picture(f"start-{start}", 0)
finally:
    end()
    for one in servers:
        one.terminate()
if black:
    sys.exit(f"no film in {', '.join(black)}")
