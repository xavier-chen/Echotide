"""Run the packaged desktop against a transcript fixture, only in a private Xvfb.

Usage: python3 tests/linux_input.py target/release/echotide
Requires Xvfb, dbus-run-session, libXtst, PyGObject and GTK 3.
"""
import ctypes as C
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time


def launch(binary):
    with tempfile.TemporaryDirectory(prefix="echotide-") as work:
        env = {k: os.environ[k] for k in ("PATH", "LANG", "LD_LIBRARY_PATH") if k in os.environ}
        env.update(HOME=work, XDG_RUNTIME_DIR=work, XDG_CONFIG_HOME=work, GDK_BACKEND="x11",
                   XDG_SESSION_TYPE="x11", NO_AT_BRIDGE="1")
        root = Path(work)
        shutil.copy2(binary, root / "echotide")
        worker = root / "echotide-voice"
        worker.write_text("""#!/usr/bin/env python3
from pathlib import Path
import sys
assert sys.argv[1:] == ["--mic", "--stream", "--api"]
print("listening", flush=True)
Path("started").touch()
if sys.stdin.readline():
    print("final\\t" + Path("transcript").read_text(), flush=True)
""")
        worker.chmod(0o700)
        (root / "config").mkdir()
        # Use a separate configuration directory from the binary.
        env["XDG_CONFIG_HOME"] = str(root / "config")
        folder = root / "config/echotide"
        folder.mkdir()
        (folder / "settings.json").write_text(json.dumps({
            "speech_api": True, "speech_base": "http://127.0.0.1:1/v1",
            "speech_model": "fixture"
        }))
        with subprocess.Popen(["Xvfb", "-displayfd", "1", "-nolisten", "tcp",
                               "-screen", "0", "1280x800x24"], env=env, stdout=subprocess.PIPE) as xvfb:
            try:
                number = int(xvfb.stdout.readline())
                env["DISPLAY"] = f":{number}"
                subprocess.run(["dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                                "--isolated", str(xvfb.pid)], cwd=root, env=env, check=True, timeout=50)
            finally:
                xvfb.terminate()


def exercise(pid):
    number = int(os.environ["DISPLAY"].removeprefix(":"))
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.connect(f"/tmp/.X11-unix/X{number}")
        peer, _, _ = struct.unpack("3i", sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        if peer != pid or Path(f"/proc/{pid}/exe").resolve().name != "Xvfb":
            raise RuntimeError("Expected our own virtual display")
    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import GLib, Gio, Gtk

    def until(condition, timeout=6):
        deadline = time.monotonic() + timeout
        while True:
            while GLib.MainContext.default().iteration(False):
                pass
            if condition():
                return
            if time.monotonic() > deadline:
                raise RuntimeError(f"Timed out at line {condition.__code__.co_firstlineno}")
            time.sleep(.02)

    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    name = "org.kde.StatusNotifierWatcher"
    interface = Gio.DBusNodeInfo.new_for_xml(f"""<node><interface name="{name}">
        <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
        <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
        </interface></node>""").interfaces[0]
    observed = []

    def register(_conn, _sender, _obj, _iface, _method, params, reply):
        observed.append(params.unpack()[0])
        reply.return_value(GLib.Variant("()", ()))

    bus.register_object("/StatusNotifierWatcher", interface, register, lambda *_: GLib.Variant("b", True))
    owned = []
    Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, lambda *_: owned.append(True), None)
    until(lambda: owned)

    x = C.CDLL("libX11.so.6")
    test = C.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = C.c_void_p
    display = C.c_void_p(x.XOpenDisplay(None))
    if not display:
        raise RuntimeError("Xvfb not accessible")

    def combo(key):
        codes = [x.XKeysymToKeycode(display, x.XStringToKeysym(v.encode()))
                 for v in ("Control_L", "Alt_L", key)]
        for code in codes:
            test.XTestFakeKeyEvent(display, code, 1, 0)
        for code in reversed(codes):
            test.XTestFakeKeyEvent(display, code, 0, 0)
        x.XSync(display, 0)
        time.sleep(.15)

    def record(text, key="space"):
        Path("started").unlink(missing_ok=True)
        Path("transcript").write_text(text)
        combo(key)
        until(lambda: Path("started").exists())

    def settle(seconds):
        deadline = time.monotonic() + seconds
        until(lambda: time.monotonic() > deadline)

    events = []
    windows = []
    for i in range(2):
        window = Gtk.Window(title="Target " + str(i))
        window.set_default_size(300, 120)
        window.move(950, 270 + i * 170)
        entry = Gtk.Entry()
        entry.connect("activate", lambda *_: events.append("return"))
        entry.connect("button-press-event", lambda *_: events.append("click"))
        window.add(entry)
        window.show_all()
        entry.grab_focus()
        windows.append(window)

    def focus(i):
        x.XSetInputFocus(display, windows[i].get_window().get_xid(), 2, 0)
        x.XSync(display, 0)
        settle(.12)

    def texts():
        return [w.get_child().get_text() for w in windows]

    with subprocess.Popen(["./echotide", "--tray"]) as app:
        try:
            until(lambda: observed)
            settle(.6)
            focus(0)
            record("复制")
            combo("space")
            until(lambda: texts() == ["复制", ""])
            settle(.7)
            record("取消录音")
            combo("Escape")
            settle(.4)
            assert texts() == ["复制", ""]
            record("切换窗口")
            focus(1)
            combo("space")
            settle(1.5)
            assert texts() == ["复制", ""]
            for phrase, event in [("单击。", "click"), ("回车。", "return")]:
                focus(0)
                record(phrase, "k")
                combo("k")
                settle(.6)
                assert events == [], "Unexpected input before confirmation"
                focus(0)
                test.XTestFakeMotionEvent(display, 0, 1050, 330, 0)
                combo("Return")
                until(lambda: events == [event])
                events.clear()
                settle(.3)
            assert app.poll() is None
            print("PASS: tray, dictation, cancellation, focus guard, confirmed click and return")
        finally:
            app.terminate()
            x.XCloseDisplay(display)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--isolated":
        exercise(int(sys.argv[2]))
    else:
        launch(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/echotide").resolve())
