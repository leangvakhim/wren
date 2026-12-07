#!/usr/bin/env python3
"""Wren's feedback receiver (Python standard library only).

The Feedback button in Wren (desktop and phone page) posts a JSON message here,
through Nginx at https://<site>/api/feedback. Each message is checked, saved
to a spool folder at once, and then turned into an issue in a PRIVATE GitHub
repo (screenshots and files are committed to that repo and linked from the
issue). When GitHub can't be reached the message stays in the spool and is
retried, so nothing is lost.

What it never does:
- store IP addresses (the rate limiter keeps salted hashes in memory only);
- deliver to a repo that isn't private (it checks before every delivery round);
- render the message as Markdown (it goes into the issue as plain text, so a
  message can't @mention people, link issues or embed pictures).

Settings (environment; on the server they come from /etc/wren-feedback/env):
  WREN_FEEDBACK_TOKEN   fine-grained GitHub token: only the feedback repo,
                        Issues + Contents read/write
  WREN_FEEDBACK_REPO    owner/name, e.g. leangvakhim/wren-feedback
  WREN_FEEDBACK_PORT    port on 127.0.0.1 (default 8790)
  WREN_FEEDBACK_SPOOL   folder for messages waiting for GitHub (default ./spool)
  WREN_FEEDBACK_API     GitHub API address (default https://api.github.com; tests)

Run:  python3 wren_feedback.py          (the systemd unit does this)
"""

import base64
import collections
import datetime
import hashlib
import http.server
import json
import logging
import os
import re
import secrets
import socketserver
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

VERSION = 1

MAX_BODY = 16 * 1024 * 1024          # base64 of 10 MB of files + the text
MAX_MESSAGE = 10_000                 # characters
MAX_EMAIL = 200
MAX_FILES = 5
MAX_FILES_BYTES = 10 * 1024 * 1024   # all files together, decoded
MAX_NAME = 120
PER_CLIENT = 5                       # messages per client ...
PER_CLIENT_WINDOW = 10 * 60          # ... per 10 minutes
PER_DAY = 200                        # messages per day from everyone
MAX_SPOOL = 2000                     # messages waiting for GitHub
MAX_BUSY = 8                         # requests handled at the same time

KINDS = {"bug": "Bug", "idea": "Idea", "other": "Feedback"}
FACES = {1: "😞", 2: "🙁", 3: "😐", 4: "🙂", 5: "😄"}
LABELS = [
    ("bug", "d73a4a", "Something doesn't work"),
    ("idea", "a2eeef", "A wish or an improvement"),
    ("other", "cfd3d7", "Anything else"),
    ("rating: 1", "b60205", "Very unhappy"),
    ("rating: 2", "e99695", "Unhappy"),
    ("rating: 3", "fbca04", "Neutral"),
    ("rating: 4", "c2e0c6", "Happy"),
    ("rating: 5", "0e8a16", "Very happy"),
    ("from: phone", "bfd4f2", "Sent from the phone page"),
]
TEXT_EXT = {"txt", "log", "md", "csv", "json"}

log = logging.getLogger("wren-feedback")


class Refused(Exception):
    """A message the sender should see (HTTP status + plain sentence)."""

    def __init__(self, status, message):
        super().__init__(message)
        self.status = status
        self.message = message


# ---------------------------------------------------------------- checking


def clean_name(name):
    """A safe file name: no folders or control characters, at most 120 chars."""
    base = re.split(r"[/\\]", str(name))[-1]
    out = "".join(c for c in base if c.isprintable() and c not in ':*?"<>|#%&{}$!`=@+')
    out = out.strip().lstrip(".")
    if len(out) > MAX_NAME:
        stem, dot, ext = out.rpartition(".")
        out = (stem[:100] + "." + ext) if dot and len(ext) <= 10 else out[:100]
    return out or "file"


def file_type(name, data):
    """The MIME type when the file is one feedback may carry, else None.

    Pictures and PDFs are recognised by their first bytes, text files must be
    UTF-8, zip files must look like zip files. Programs, SVG (can hold
    scripts), office files etc. are refused.
    """
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if data.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    if data.startswith((b"GIF87a", b"GIF89a")):
        return "image/gif"
    if len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "image/webp"
    if data.startswith(b"%PDF-"):
        return "application/pdf"
    ext = name.rpartition(".")[2].lower() if "." in name else ""
    if ext == "zip" and data.startswith(b"PK\x03\x04"):
        return "application/zip"
    if ext in TEXT_EXT:
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            return None
        if "\x00" in text:
            return None
        return "application/json" if ext == "json" else "text/plain"
    return None


def check(payload):
    """Validates a decoded JSON message; returns the cleaned record."""
    if not isinstance(payload, dict):
        raise Refused(400, "The message isn't in the expected format.")
    if payload.get("v") != VERSION:
        raise Refused(400, "This version of Wren sends feedback in an old format. Update Wren and try again.")
    kind = payload.get("kind")
    if kind not in KINDS:
        raise Refused(400, "Choose Bug, Idea or Something else.")
    rating = payload.get("rating")
    if rating is not None and (type(rating) is not int or not 1 <= rating <= 5):
        raise Refused(400, "The rating must be 1 to 5.")
    message = payload.get("message")
    if not isinstance(message, str) or not message.strip():
        raise Refused(400, "Write a message first.")
    message = message.replace("\r\n", "\n").strip()
    if len(message) > MAX_MESSAGE:
        raise Refused(400, "The message is too long (at most 10,000 characters).")
    email = payload.get("email") or None
    if email is not None:
        if not isinstance(email, str) or len(email) > MAX_EMAIL or not re.fullmatch(r"[^@\s<>()\[\]`]+@[^@\s<>()\[\]`]+\.[^@\s<>()\[\]`]+", email.strip()):
            raise Refused(400, "That doesn't look like an email address.")
        email = email.strip()

    diagnostics = payload.get("diagnostics")
    if diagnostics is not None:
        if not isinstance(diagnostics, dict):
            raise Refused(400, "The technical info isn't in the expected format.")
        diagnostics = clean_diagnostics(diagnostics)

    files = payload.get("files") or []
    if not isinstance(files, list):
        raise Refused(400, "The files aren't in the expected format.")
    if len(files) > MAX_FILES:
        raise Refused(400, "At most 5 files per message.")
    out_files, total, names = [], 0, set()
    for f in files:
        if not isinstance(f, dict) or not isinstance(f.get("name"), str) or not isinstance(f.get("data"), str):
            raise Refused(400, "The files aren't in the expected format.")
        try:
            data = base64.b64decode(f["data"], validate=True)
        except ValueError:
            raise Refused(400, "A file couldn't be read.") from None
        name = clean_name(f["name"])
        if not data:
            raise Refused(400, f'"{name}" is empty.')
        total += len(data)
        if total > MAX_FILES_BYTES:
            raise Refused(413, "The files are larger than 10 MB together.")
        mime = file_type(name, data)
        if mime is None:
            raise Refused(415, f'"{name}" can\'t be sent. Feedback takes pictures, PDFs, text files (txt, log, md, csv, json) and zip files.')
        # Two files with the same name would overwrite each other in the repo.
        stem, dot, ext = name.rpartition(".")
        n = 2
        while name.lower() in names:
            name = f"{stem} ({n}).{ext}" if dot else f"{ext} ({n})"
            n += 1
        names.add(name.lower())
        out_files.append({"name": name, "type": mime, "data": f["data"]})

    return {
        "kind": kind,
        "rating": rating,
        "message": message,
        "email": email,
        "diagnostics": diagnostics,
        "files": out_files,
    }


def short(value, limit=120):
    if value is None:
        return None
    return "".join(c for c in str(value) if c.isprintable())[:limit]


def clean_diagnostics(d):
    clis = d.get("clis") if isinstance(d.get("clis"), dict) else {}
    return {
        "app": short(d.get("app"), 40),
        "os": short(d.get("os"), 120),
        "from": short(d.get("from"), 120),
        "clis": {short(k, 30): short(v, 120) for k, v in list(clis.items())[:8]},
    }


# ---------------------------------------------------------------- the issue


def fence(text):
    """Plain text in a code block whose fence is longer than any backtick run inside."""
    longest = max((len(m) for m in re.findall(r"`+", text)), default=0)
    bar = "`" * max(3, longest + 1)
    return f"{bar}text\n{text}\n{bar}"


def cell(value):
    """A table cell: plain text, shown as code so nothing in it is formatted."""
    if value is None or value == "":
        return "not found"
    value = str(value).replace("`", "'").replace("|", "/")
    return f"`{value}`"


def issue_title(record):
    first = next((line.strip() for line in record["message"].splitlines() if line.strip()), "")
    first = re.sub(r"\s+", " ", first)
    if len(first) > 72:
        first = first[:70].rstrip() + "…"
    return f"{KINDS[record['kind']]}: {first}"


def issue_body(record, links):
    parts = []
    head = [f"**{KINDS[record['kind']]}**"]
    if record["rating"]:
        head.append(f"rating {record['rating']}/5 {FACES[record['rating']]}")
    d = record["diagnostics"]
    if d and d.get("app"):
        head.append(f"Wren {cell(d['app'])}")
    head.append(f"received {record['received']}")
    parts.append(" · ".join(head))
    parts.append(fence(record["message"]))
    if record["email"]:
        parts.append(f"**Reply to:** {cell(record['email'])}")
    else:
        parts.append("_No reply address given._")
    if links:
        lines = ["**Files**", ""]
        for f in links:
            if f["type"].startswith("image/"):
                lines.append(f"![{f['name']}]({f['url']})")
            else:
                lines.append(f"- [{f['name']}]({f['url']})")
        parts.append("\n".join(lines))
    if d:
        rows = ["**Technical info**", "", "| | |", "|---|---|"]
        rows.append(f"| Wren | {cell(d.get('app'))} |")
        rows.append(f"| System | {cell(d.get('os'))} |")
        if d.get("from"):
            rows.append(f"| Sent from | {cell(d.get('from'))} |")
        for name, version in d.get("clis", {}).items():
            rows.append(f"| {cell(name)} | {cell(version)} |")
        parts.append("\n".join(rows))
    else:
        parts.append("_The sender left out the technical info._")
    parts.append(f"<sub>Feedback id {record['id']}</sub>")
    return "\n\n".join(parts)


def issue_labels(record):
    labels = [record["kind"]]
    if record["rating"]:
        labels.append(f"rating: {record['rating']}")
    d = record["diagnostics"] or {}
    if (d.get("from") or "").startswith("phone"):
        labels.append("from: phone")
    return labels


# ---------------------------------------------------------------- GitHub


class GitHubError(Exception):
    pass


class GitHub:
    def __init__(self, token, repo, api="https://api.github.com"):
        self.token = token
        self.repo = repo
        self.api = api.rstrip("/")
        self.labels_ready = False

    def call(self, method, path, body=None, ok=(200, 201)):
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(
            f"{self.api}{path}",
            data=data,
            method=method,
            headers={
                "Authorization": f"Bearer {self.token}",
                "Accept": "application/vnd.github+json",
                "X-GitHub-Api-Version": "2022-11-28",
                "User-Agent": "wren-feedback",
                **({"Content-Type": "application/json"} if data is not None else {}),
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                status, raw = resp.status, resp.read()
        except urllib.error.HTTPError as e:
            status, raw = e.code, e.read()
        except (urllib.error.URLError, OSError) as e:
            raise GitHubError(f"{method} {path}: {e}") from None
        if status not in ok:
            raise GitHubError(f"{method} {path}: HTTP {status} {raw[:300]!r}")
        return status, (json.loads(raw) if raw else None)

    def check_private(self):
        _, repo = self.call("GET", f"/repos/{self.repo}")
        if not repo.get("private"):
            raise GitHubError(f"{self.repo} is not private: refusing to deliver feedback there")

    def ensure_labels(self):
        if self.labels_ready:
            return
        for name, color, description in LABELS:
            # 422 = it already exists
            self.call("POST", f"/repos/{self.repo}/labels", {"name": name, "color": color, "description": description}, ok=(201, 422))
        self.labels_ready = True

    def upload(self, path, data_b64, message):
        quoted = urllib.parse.quote(path)
        status, res = self.call("PUT", f"/repos/{self.repo}/contents/{quoted}", {"message": message, "content": data_b64}, ok=(201, 422))
        if status == 422:
            # Already there (a retry after a crash): use the existing file.
            _, res = self.call("GET", f"/repos/{self.repo}/contents/{quoted}")
            return res["html_url"] + "?raw=true"
        return res["content"]["html_url"] + "?raw=true"

    def create_issue(self, title, body, labels):
        _, res = self.call("POST", f"/repos/{self.repo}/issues", {"title": title, "body": body, "labels": labels})
        return res["number"]


# ---------------------------------------------------------------- spool + delivery


class Spool:
    """Messages waiting for GitHub, one JSON file each (readable only by the service)."""

    def __init__(self, folder):
        self.folder = folder
        os.makedirs(folder, mode=0o700, exist_ok=True)

    def path(self, mid):
        return os.path.join(self.folder, f"{mid}.json")

    def save(self, record):
        tmp = self.path(record["id"]) + ".tmp"
        fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(record, f)
        os.replace(tmp, self.path(record["id"]))

    def ids(self):
        return sorted(n[:-5] for n in os.listdir(self.folder) if n.endswith(".json"))

    def load(self, mid):
        with open(self.path(mid), encoding="utf-8") as f:
            return json.load(f)

    def remove(self, mid):
        try:
            os.remove(self.path(mid))
        except FileNotFoundError:
            pass


def deliver(gh, spool, record):
    """Files first (progress saved after each), then the issue."""
    links = record.setdefault("links", [])
    done = {f["name"] for f in links}
    month = record["id"][:4] + "-" + record["id"][4:6]
    for f in record["files"]:
        if f["name"] in done:
            continue
        url = gh.upload(f"feedback/{month}/{record['id']}/{f['name']}", f["data"], f"Feedback {record['id']}: {f['name']}")
        links.append({"name": f["name"], "type": f["type"], "url": url})
        spool.save(record)
    return gh.create_issue(issue_title(record), issue_body(record, links), issue_labels(record))


class Deliverer(threading.Thread):
    """Delivers spooled messages; retries with growing pauses while GitHub fails."""

    def __init__(self, gh, spool):
        super().__init__(daemon=True, name="deliver")
        self.gh = gh
        self.spool = spool
        self.wake = threading.Event()
        self.delay = 0

    def run(self):
        while True:
            self.wake.wait(timeout=self.delay or None)
            self.wake.clear()
            self.delay = 0 if self.round() else min(max(self.delay * 2, 60), 6 * 3600)

    def round(self):
        """True when the spool is empty afterwards."""
        ids = self.spool.ids()
        if not ids:
            return True
        if self.gh is None:
            log.warning("%d message(s) waiting: WREN_FEEDBACK_TOKEN / WREN_FEEDBACK_REPO not set", len(ids))
            return False
        try:
            self.gh.check_private()
            self.gh.ensure_labels()
        except GitHubError as e:
            log.warning("GitHub not ready (%d waiting): %s", len(ids), e)
            return False
        for mid in ids:
            try:
                record = self.spool.load(mid)
            except (OSError, ValueError) as e:
                log.error("unreadable spool file %s: %s", mid, e)
                os.replace(self.spool.path(mid), self.spool.path(mid) + ".bad")
                continue
            try:
                number = deliver(self.gh, self.spool, record)
            except GitHubError as e:
                log.warning("delivery of %s failed, will retry: %s", mid, e)
                return False
            self.spool.remove(mid)
            log.info("delivered %s as issue #%s", mid, number)
        return not self.spool.ids()


# ---------------------------------------------------------------- limits


class Limiter:
    def __init__(self, per_client=PER_CLIENT, window=PER_CLIENT_WINDOW, per_day=PER_DAY, clock=time.time):
        self.per_client = per_client
        self.window = window
        self.per_day = per_day
        self.clock = clock
        self.lock = threading.Lock()
        self.hits = collections.defaultdict(collections.deque)
        self.day = None
        self.today = 0
        self.salt = secrets.token_bytes(16)

    def allow(self, client):
        now = self.clock()
        key = hashlib.sha256(self.salt + client.encode()).hexdigest()
        with self.lock:
            day = datetime.datetime.fromtimestamp(now, datetime.timezone.utc).date()
            if day != self.day:
                self.day, self.today = day, 0
                self.salt = secrets.token_bytes(16)
                self.hits.clear()
                key = hashlib.sha256(self.salt + client.encode()).hexdigest()
            q = self.hits[key]
            while q and q[0] <= now - self.window:
                q.popleft()
            if len(q) >= self.per_client:
                raise Refused(429, "You've sent several messages in a short time. Please try again in a few minutes.")
            if self.today >= self.per_day:
                raise Refused(429, "The feedback inbox is full for today. Please try again tomorrow.")
            q.append(now)
            self.today += 1
            # forget quiet clients
            if len(self.hits) > 10_000:
                for k in [k for k, v in self.hits.items() if not v or v[-1] <= now - self.window]:
                    del self.hits[k]


# ---------------------------------------------------------------- HTTP


def new_id(now=None):
    now = now or datetime.datetime.now(datetime.timezone.utc)
    return now.strftime("%Y%m%d-%H%M%S-") + secrets.token_hex(3)


class Handler(http.server.BaseHTTPRequestHandler):
    server_version = "wren-feedback"
    sys_version = ""
    timeout = 30  # seconds per read: a slow sender can't hold a thread forever

    def log_message(self, fmt, *args):  # no IPs or paths in the log
        pass

    def reply(self, status, body):
        raw = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        if self.path == "/health":
            self.reply(200, {"ok": True})
        else:
            self.reply(404, {"error": "Not found."})

    def do_POST(self):
        app = self.server.app
        if not app.busy.acquire(blocking=False):
            self.reply(503, {"error": "The feedback server is busy. Please try again in a minute."})
            return
        try:
            mid = app.receive(self)
            self.reply(200, {"ok": True, "id": mid})
        except Refused as e:
            self.close_connection = True
            self.reply(e.status, {"error": e.message})
        except Exception:  # never show internals
            log.exception("unexpected error")
            self.reply(500, {"error": "The feedback server had a problem. Please try again later."})
        finally:
            app.busy.release()


class App:
    def __init__(self, spool, deliverer=None, limiter=None):
        self.spool = spool
        self.deliverer = deliverer
        self.limiter = limiter or Limiter()
        self.busy = threading.BoundedSemaphore(MAX_BUSY)

    def receive(self, h):
        if h.path != "/feedback":
            raise Refused(404, "Not found.")
        # A custom header + JSON: a web page elsewhere can't post here from a browser
        # without a CORS preflight, which this server never answers.
        if h.headers.get("X-Wren-Feedback") != "1" or not (h.headers.get("Content-Type") or "").startswith("application/json"):
            raise Refused(400, "This address only takes feedback from Wren.")
        try:
            length = int(h.headers.get("Content-Length") or "")
        except ValueError:
            raise Refused(411, "The message has no length.") from None
        if length < 0 or length > MAX_BODY:
            raise Refused(413, "The message is too large (at most 10 MB of files).")
        # Nginx passes the visitor's address; anything else is the local caller.
        client = h.headers.get("X-Wren-Client") or h.client_address[0]
        self.limiter.allow(client)
        raw = h.rfile.read(length)
        if len(raw) != length:
            raise Refused(400, "The message arrived incomplete.")
        try:
            payload = json.loads(raw)
        except ValueError:
            raise Refused(400, "The message isn't in the expected format.") from None
        record = check(payload)
        if len(self.spool.ids()) >= MAX_SPOOL:
            raise Refused(503, "The feedback inbox is full right now. Please try again later.")
        record["id"] = new_id()
        record["received"] = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
        self.spool.save(record)
        if self.deliverer:
            self.deliverer.wake.set()
        log.info("received %s (%s, %d file(s))", record["id"], record["kind"], len(record["files"]))
        return record["id"]


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_server(port, app):
    srv = Server(("127.0.0.1", port), Handler)
    srv.app = app
    return srv


def main():
    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(message)s")
    token = os.environ.get("WREN_FEEDBACK_TOKEN", "").strip()
    repo = os.environ.get("WREN_FEEDBACK_REPO", "").strip()
    port = int(os.environ.get("WREN_FEEDBACK_PORT", "8790"))
    spool = Spool(os.environ.get("WREN_FEEDBACK_SPOOL") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "spool"))
    gh = GitHub(token, repo, os.environ.get("WREN_FEEDBACK_API") or "https://api.github.com") if token and repo else None
    if gh is None:
        log.warning("WREN_FEEDBACK_TOKEN / WREN_FEEDBACK_REPO not set: messages are kept in the spool only")
    deliverer = Deliverer(gh, spool)
    deliverer.start()
    deliverer.wake.set()  # anything left from before a restart
    srv = make_server(port, App(spool, deliverer))
    log.info("listening on 127.0.0.1:%d, delivering to %s", port, repo or "(nowhere yet)")
    srv.serve_forever()


if __name__ == "__main__":
    main()
