"""Runs Sellbird next to the app and passes requests to it. Reads one JSON object on stdin, writes one on stdout.

engine.py probe | start | ask | config | train | mail | people. `serve` is the watcher that `start` leaves running, and `sellbird` is Sellbird itself.
"""

import concurrent.futures
import contextlib
import copy
import csv
import http.client
import imaplib
import json
import os
import re
import secrets
import shutil
import signal
import smtplib
import socket
import sqlite3
import ssl
import subprocess
import sys
import tempfile
import time
from pathlib import Path

WINDOWS = os.name == "nt"
POLL = 2
QUIET_POLLS = 45
READY_WITHIN = 90


class Trouble(Exception):
    """A short code the plugin turns into a sentence, and what was said."""

    def __init__(self, code, detail=""):
        super().__init__(code)
        self.code, self.detail = code, str(detail)[-600:]


def read_json(path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def write_json(path, value):
    tmp = Path(f"{path}.tmp")
    tmp.write_text(json.dumps(value), encoding="utf-8")
    os.replace(tmp, path)


def private(path, flags):
    return os.open(path, flags | os.O_WRONLY | os.O_CREAT, 0o600)


def tail(path, size=600):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace").strip()[-size:]
    except OSError:
        return ""


def config_file(home):
    """Sellbird's own settings file, made from the one it ships."""
    local = home / "sellbird.local.yaml"
    if not local.exists():
        shipped = Path(sys.prefix) / "share" / "sellbird" / "sellbird.yaml"
        shutil.copyfile(shipped, local)
    return local


def lay(data, values):
    for name, value in values.items():
        *parents, last = name.split(".")
        node = data
        for part in parents:
            if not isinstance(node.get(part), dict):
                node[part] = {}
            node = node[part]
        node[last] = value


def write_checked(path, data):
    """Sellbird stops working altogether on a settings file it does not accept, so its own loader reads this first."""
    import yaml
    from sellbird.config import ConfigError, load_config

    path.write_text(yaml.safe_dump(data, default_flow_style=False, sort_keys=False, allow_unicode=True), encoding="utf-8")
    try:
        load_config(str(path))
    except (ConfigError, ValueError) as e:
        path.unlink()
        raise Trouble("opt_out_words" if "opt_out_line" in str(e) else "failed", e) from e


def set_config(home, values, only_new=False, later=None):
    """`values`: dotted names and what to put there. `only_new`: only when the file did not exist yet.
    `later`: what Sellbird is about to be given. It is checked together with `values`, not written."""
    import yaml

    fresh = not (home / "sellbird.local.yaml").exists()
    path = config_file(home)
    if not values or (only_new and not fresh):
        return
    data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    lay(data, values)
    tmp = path.with_name(path.name + ".tmp")
    if later:
        both = copy.deepcopy(data)
        lay(both, later)
        write_checked(tmp, both)
    write_checked(tmp, data)
    os.replace(tmp, path)


def request(port, method, path, body=None, token=None, timeout=60):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        headers = {"Accept": "application/json"}
        if token:
            headers["Authorization"] = f"Bearer {token}"
        data = None
        if body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        conn.request(method, path, data, headers)
        reply = conn.getresponse()
        raw = reply.read()
    finally:
        conn.close()
    try:
        return reply.status, json.loads(raw)
    except ValueError:
        return reply.status, None


def dashboard(home):
    """The port of our own dashboard. The token goes only to a server that knows the id Sellbird wrote down."""
    info = read_json(home / "data" / "dashboard.json")
    if not info:
        raise Trouble("off")
    try:
        status, body = request(info["port"], "GET", "/api/instance", timeout=10)
    except (OSError, http.client.HTTPException) as e:
        raise Trouble("off", e) from e
    if status != 200 or not isinstance(body, dict) or body.get("instance") != info.get("instance"):
        raise Trouble("off")
    return info["port"]


def token(home, who):
    name = "agent-token" if who == "agent" else "dashboard-token"
    return (home / "data" / name).read_text(encoding="ascii").strip()


def ask(given):
    home = Path(given["home"])
    port = dashboard(home)

    def one(call):
        try:
            status, body = request(port, call["method"], call["path"], call.get("body"), token(home, call.get("as")))
            return {"status": status, "body": body}
        except (OSError, http.client.HTTPException) as e:
            return {"status": 0, "body": {"error": str(e)}}

    # Changes to its settings file each write the whole file, so those take turns.
    with concurrent.futures.ThreadPoolExecutor(1 if given.get("in_turn") else 8) as pool:
        return {"answers": list(pool.map(one, given["calls"]))}


def make_agent_token(home):
    path = home / "data" / "agent-token"
    try:
        fd = private(path, os.O_EXCL)
    except FileExistsError:
        return
    with os.fdopen(fd, "w", encoding="ascii") as f:
        f.write(secrets.token_urlsafe(32))


def detached(args, env):
    options = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL, "env": env}
    if not WINDOWS:
        return subprocess.Popen(args, start_new_session=True, **options)
    flags = subprocess.CREATE_NO_WINDOW | subprocess.CREATE_NEW_PROCESS_GROUP
    try:
        return subprocess.Popen(args, creationflags=flags | subprocess.CREATE_BREAKAWAY_FROM_JOB, **options)
    except OSError:
        return subprocess.Popen(args, creationflags=flags, **options)


def engine_env(home, extra):
    env = {**os.environ, **extra, "SELLBIRD_HOME": str(home), "PYTHONUTF8": "1", "PYTHONNOUSERSITE": "1"}
    local_bin = Path.home() / ".local" / "bin"
    if not shutil.which("claude") and local_bin.is_dir():
        env["PATH"] = env.get("PATH", "") + os.pathsep + str(local_bin)
    return env


def forget_pause(home):
    """Sellbird takes back "Claude is missing" only in the process that said it, so after a restart it would stay for good."""
    if (home / "data" / "sellbird.db").exists():
        with contextlib.closing(sqlite3.connect(home / "data" / "sellbird.db", timeout=10)) as db, db, contextlib.suppress(sqlite3.OperationalError):
            db.execute("DELETE FROM settings WHERE key = 'brain_status'")


def start(given):
    home, link = Path(given["home"]), Path(given["link"])
    (home / "data").mkdir(parents=True, exist_ok=True)
    link.mkdir(parents=True, exist_ok=True)
    port = still_on(home, link)
    if port:
        return {"port": port}
    set_config(home, given.get("first"), only_new=True)
    # Sellbird asks for this file before it works. Keys stay with the app, so it is empty.
    os.close(private(home / ".env", 0))
    make_agent_token(home)
    forget_pause(home)
    for name in ("run.json", "stop"):
        (link / name).unlink(missing_ok=True)
    child = detached([sys.executable, "-I", __file__, "serve", str(home), str(link)], engine_env(home, given.get("env") or {}))
    until = time.monotonic() + READY_WITHIN
    while time.monotonic() < until:
        state = read_json(link / "run.json") or {}
        if state.get("state") == "failed" or child.poll() is not None:
            raise Trouble("start", state.get("detail") or tail(link / "sellbird.log"))
        if state.get("state") == "on":
            return {"port": state["port"]}
        time.sleep(0.2)
    (link / "stop").touch()
    raise Trouble("start", tail(link / "sellbird.log"))


def still_on(home, link):
    """The port of a dashboard that is up and watched. One that is ending or has no watcher is out of the way afterwards."""
    until = time.monotonic() + READY_WITHIN
    while (link / "stop").exists() and watched(link) and time.monotonic() < until:
        time.sleep(0.3)
    try:
        port = dashboard(home)
    except Trouble:
        port = None
    if port and watched(link):
        return port
    stop_work(home)
    stop_leftover(home)
    old = (read_json(link / "run.json") or {}).get("dashboard")
    if port and old and "sellbird dashboard" in command_of(old):
        os.kill(old, signal.SIGTERM)
        time.sleep(1)
    return None


def watched(link):
    state = read_json(link / "run.json") or {}
    try:
        age = time.time() - (link / "run.json").stat().st_mtime
    except OSError:
        return False
    return state.get("state") in ("starting", "on") and age < 5 * POLL


def end(process):
    if process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(15)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(5)


def stop_work(home):
    """Ends Sellbird's own loop, which runs apart from the dashboard."""
    try:
        port = dashboard(home)
        request(port, "POST", "/api/sellbird/stop", token=token(home, "user"), timeout=20)
    except (Trouble, OSError, http.client.HTTPException):
        pass


def beat_of(link):
    try:
        return (link / "beat").stat().st_mtime_ns
    except OSError:
        return None


def serve(home, link):
    """Keeps the dashboard while the plugin touches `beat`, and ends everything once it stops or `stop` appears."""
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    halt = []
    if not WINDOWS:
        signal.signal(signal.SIGTERM, lambda *_: halt.append(True))
    with os.fdopen(private(link / "sellbird.log", os.O_TRUNC), "wb") as log:
        # Its first line on stdout is a link with the key to the dashboard, so stdout is not kept.
        process = subprocess.Popen(
            [sys.executable, "-P", __file__, "sellbird", "dashboard", "--port", str(port)],
            cwd=home, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=log,
        )
    state = {"state": "starting", "port": port, "pid": os.getpid(), "dashboard": process.pid}
    write_json(link / "run.json", state)
    last, quiet = beat_of(link), 0
    try:
        while process.poll() is None and not halt and not (link / "stop").exists() and quiet < QUIET_POLLS:
            if state["state"] == "starting":
                try:
                    if dashboard(home) == port:
                        # The first request makes its tables. Two at once would trip over each other.
                        request(port, "GET", "/api/sellbird/status", token=token(home, "user"))
                        state["state"] = "on"
                        write_json(link / "run.json", state)
                except (Trouble, OSError, http.client.HTTPException):
                    pass
                time.sleep(0.2)
                continue
            time.sleep(POLL)
            os.utime(link / "run.json")
            beat = beat_of(link)
            # Polls, not time: a computer that slept did not lose its plugin.
            quiet = quiet + 1 if beat == last else 0
            last = beat
        crashed = process.poll() is not None
        if crashed:
            stop_leftover(home)
        else:
            stop_work(home)
            end(process)
        write_json(link / "run.json", {"state": "failed", "detail": tail(link / "sellbird.log")} if crashed else {"state": "off"})
    finally:
        end(process)


def sellbird():
    """Its first map server refuses it by name (406) and its second is often too busy (504). It asks on, slowly and under its own name."""
    from sellbird import cli
    from sellbird.collectors.discover import OpenStreetMap

    first, second = OpenStreetMap.ENDPOINTS
    OpenStreetMap.ENDPOINTS = (first, second, second, second)
    OpenStreetMap.RETRY_STATUSES |= {406}
    OpenStreetMap.BACKOFF = 15
    del sys.argv[0]
    cli.main()


def stop_leftover(home):
    """The loop of a dashboard that is gone: its number is in the file Sellbird keeps."""
    pid = tail(home / "data" / "sellbird.pid")
    if pid.isdigit() and "sellbird run" in command_of(int(pid)):
        try:
            os.kill(int(pid), signal.SIGTERM)
        except OSError:
            pass


def command_of(pid):
    """What a process was started with. A number alone may belong to another program by now."""
    ask_system = ["ps", "-ww", "-o", "command=", "-p", str(pid)]
    if WINDOWS:
        ask_system = ["powershell", "-NoProfile", "-Command", f"(Get-CimInstance Win32_Process -Filter 'ProcessId={int(pid)}').CommandLine"]
    try:
        return subprocess.run(ask_system, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=20, check=False).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def probe(_given):
    path = os.pathsep.join([os.environ.get("PATH", ""), str(Path.home() / ".local" / "bin")])
    return {name: bool(shutil.which(name, path=path)) for name in ("claude", "codex")}


def train(given):
    """Reads the person's website. The output goes to a file, where the plugin reads how far it is."""
    home, link = Path(given["home"]), Path(given["link"])
    log = link / "train.log"
    with os.fdopen(private(log, os.O_TRUNC), "wb") as out:
        done = subprocess.run(
            [sys.executable, "-u", "-m", "sellbird", "train", given["url"], str(given.get("pages", 15))],
            cwd=home, env=engine_env(home, {}), stdin=subprocess.DEVNULL, stdout=out, stderr=out, check=False,
        )
    said = tail(log, 20_000)
    if done.returncode or "\nERROR: " in said:
        raise Trouble("train", said.rpartition("\nERROR: ")[2])
    return {}


def mail(given):
    """Signs in to both servers and sends nothing."""
    address, password = given["username"], given["password"]
    context = ssl.create_default_context()
    try:
        port = int(given["smtp_port"])
        if port == 465:
            box = smtplib.SMTP_SSL(given["smtp_host"], port, timeout=20, context=context)
        else:
            box = smtplib.SMTP(given["smtp_host"], port, timeout=20)
        with box:
            if port != 465:
                box.starttls(context=context)
            box.login(address, password)
    except smtplib.SMTPAuthenticationError as e:
        raise Trouble("mail_login", e.smtp_error.decode("utf-8", "replace") if isinstance(e.smtp_error, bytes) else e) from e
    except (OSError, smtplib.SMTPException) as e:
        raise Trouble("mail_out", e) from e
    try:
        inbox = imaplib.IMAP4_SSL(given["imap_host"], int(given["imap_port"]), ssl_context=context, timeout=20)
    except (OSError, imaplib.IMAP4.error) as e:
        raise Trouble("mail_in", e) from e
    try:
        inbox.login(address, password)
    except imaplib.IMAP4.error as e:
        raise Trouble("mail_in_login", e) from e
    finally:
        try:
            inbox.logout()
        except (OSError, imaplib.IMAP4.error):
            pass
    return {}


def people(given):
    """Adds a list of people the person has. Nobody is written to by this."""
    home = Path(given["home"])
    with tempfile.TemporaryDirectory(dir=given["link"]) as folder:
        path = Path(folder) / "people.csv"
        with open(path, "w", encoding="utf-8", newline="") as f:
            out = csv.writer(f)
            out.writerow(("email", "name", "company", "title"))
            out.writerows([p.get(k, "") for k in ("email", "name", "company", "title")] for p in given["people"])
        done = subprocess.run(
            [sys.executable, "-m", "sellbird", "import", str(path)],
            cwd=home, env=engine_env(home, given.get("env") or {}), stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", check=False,
        )
    if done.returncode:
        raise Trouble("people", done.stdout + done.stderr)
    found = {
        "added": r"Added (\d+) of", "verified": r"(\d+) verified", "risky": r"(\d+) catch-all", "guess": r"(\d+) not checked",
        "already": r"(\d+) already in People", "never": r"(\d+) on your never-email", "invalid": r"(\d+) address does not exist",
    }
    return {k: int(m.group(1)) if (m := re.search(v, done.stdout)) else 0 for k, v in found.items()}


def config(given):
    set_config(Path(given["home"]), given["set"], later=given.get("later"))
    return {}


def main():
    what = sys.argv[1]
    if what == "serve":
        serve(Path(sys.argv[2]), Path(sys.argv[3]))
        return
    if what == "sellbird":
        sellbird()
        return
    verbs = {"probe": probe, "start": start, "ask": ask, "config": config, "train": train, "mail": mail, "people": people}
    try:
        out = verbs[what](json.loads(sys.stdin.buffer.read() or b"{}"))
    except Trouble as e:
        out = {"trouble": e.code, "detail": e.detail}
    except Exception as e:
        out = {"trouble": "failed", "detail": f"{type(e).__name__}: {e}"[-600:]}
    sys.stdout.buffer.write(json.dumps(out).encode())


if __name__ == "__main__":
    main()
