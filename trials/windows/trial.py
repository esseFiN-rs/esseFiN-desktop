"""Runs esseFiN on a Windows computer that nobody uses, with a pretend server, and takes pictures.

    python trial.py PROGRAM FAKE_SERVER PICTURES [short]

With `short` it only starts a film.
"""

import ctypes
import os
import pathlib
import subprocess
import sys
import time
from ctypes import wintypes

from PIL import ImageGrab

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import pretend

program, server, pictures = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
pictures.mkdir(parents=True, exist_ok=True)
user = ctypes.WinDLL("user32", use_last_error=True)
user.SetProcessDPIAware()


def windows_of(pid):
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def look(window, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(window):
            r = wintypes.RECT()
            user.GetWindowRect(window, ctypes.byref(r))
            found.append((window, (r.left, r.top, r.right, r.bottom)))
        return True

    user.EnumWindows(look, 0)
    return found


def at(window, x, y):
    p = wintypes.POINT(x, y)
    user.ClientToScreen(window, ctypes.byref(p))
    return p.x, p.y


def click(window, x, y, press=True):
    user.SetCursorPos(*at(window, x, y))
    time.sleep(0.3)
    if press:
        user.mouse_event(2, 0, 0, 0, 0)
        time.sleep(0.05)
        user.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.4)


def key(code, shift=False):
    if shift:
        user.keybd_event(0x10, 0, 0, 0)
    user.keybd_event(code, 0, 0, 0)
    time.sleep(0.03)
    user.keybd_event(code, 0, 2, 0)
    if shift:
        user.keybd_event(0x10, 0, 2, 0)
    time.sleep(0.03)


def write(text):
    for letter in text:
        code = user.VkKeyScanW(ctypes.c_wchar(letter))
        key(code & 0xFF, bool(code & 0x100))


ENTER, SPACE, ESCAPE = 0x0D, 0x20, 0x1B
number = 0


def picture(name):
    global number
    number += 1
    ImageGrab.grab(all_screens=False).save(pictures / f"{number:02}-{name}.png")
    print(number, name, windows_of(app.pid), "still runs" if app.poll() is None else f"ENDED with {app.returncode}", flush=True)


profile = pathlib.Path("out").resolve() / f"profile-{pictures.name}"
asks = pretend.settle(profile)
servers = pretend.start(server, pictures / "server.log")
app = subprocess.Popen([program], env={**os.environ, **asks}, stderr=open(pictures / "app.log", "w"))
try:
    time.sleep(6)
    picture("start")
    window, _ = max(windows_of(app.pid), key=lambda w: (w[1][2] - w[1][0]) * (w[1][3] - w[1][1]))
    user.SetForegroundWindow(window)
    write(pretend.SERVER)
    key(ENTER)
    time.sleep(2)
    picture("server")
    click(window, 660, 536)
    write("demo")
    key(ENTER)
    time.sleep(4)
    picture("home")
    click(window, 353, 374)
    time.sleep(6)
    picture("film")
    time.sleep(1)
    picture("film-later")
    click(window, 600, 300, press=False)
    time.sleep(0.5)
    picture("controls")
    if sys.argv[4:] == ["short"]:
        sys.exit()
    user.MoveWindow(window, 60, 40, 1000, 640, True)
    time.sleep(1.5)
    picture("smaller")
    key(SPACE)
    time.sleep(1)
    user.MoveWindow(window, 60, 40, 1500, 900, True)
    time.sleep(1.5)
    picture("larger-while-paused")
    key(SPACE)
    time.sleep(1)
    write("f")
    time.sleep(2)
    picture("fullscreen")
    write("f")
    time.sleep(1.5)
    write("p")
    time.sleep(3)
    picture("small-player")
    # (The small one has no keys until somebody goes there.)
    small = min(windows_of(app.pid), key=lambda w: (w[1][2] - w[1][0]) * (w[1][3] - w[1][1]))[0]
    user.SetForegroundWindow(small)
    time.sleep(0.5)
    write("p")
    time.sleep(3)
    picture("back-again")
    key(ESCAPE)
    time.sleep(2)
    picture("after-the-film")
finally:
    if app.poll() is None:
        app.terminate()
    for one in servers:
        one.terminate()
