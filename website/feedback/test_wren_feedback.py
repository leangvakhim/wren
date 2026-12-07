"""Tests for the feedback receiver, against a fake GitHub API.

Run:  python3 -m unittest discover -s website/feedback -v
"""

import base64
import http.client
import http.server
import json
import os
import shutil
import tempfile
import threading
import time
import unittest
import urllib.parse

import wren_feedback as wf

PNG = b"\x89PNG\r\n\x1a\n" + b"\x00" * 40
B64 = lambda b: base64.b64encode(b).decode()  # noqa: E731


def message(**over):
    m = {
        "v": 1,
        "kind": "bug",
        "rating": 4,
        "message": "The pane froze after I pressed Stop.\nSecond line.",
        "email": "someone@example.com",
        "diagnostics": {"app": "0.2.9", "os": "macOS 26.2 (arm64)", "from": "desktop", "clis": {"claude": "2.1.310 (Claude Code)", "codex": None}},
        "files": [],
    }
    m.update(over)
    return m


class FakeGitHub:
    """Just enough of the GitHub API: repo, labels, contents, issues."""

    def __init__(self):
        self.private = True
        self.down = False
        self.calls = []
        self.files = {}
        self.labels = set()
        self.issues = []
        fake = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def answer(self, status, body=None):
                raw = json.dumps(body).encode() if body is not None else b""
                self.send_response(status)
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

            def handle_any(self, method):
                n = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(n)) if n else None
                fake.calls.append((method, self.path, body, self.headers.get("Authorization")))
                if fake.down:
                    return self.answer(502, {"message": "down"})
                p = self.path
                if method == "GET" and p == "/repos/o/fb":
                    return self.answer(200, {"private": fake.private, "default_branch": "main"})
                if method == "POST" and p == "/repos/o/fb/labels":
                    if body["name"] in fake.labels:
                        return self.answer(422, {"message": "already_exists"})
                    fake.labels.add(body["name"])
                    return self.answer(201, {})
                if p.startswith("/repos/o/fb/contents/"):
                    quoted = p[len("/repos/o/fb/contents/"):]
                    path = urllib.parse.unquote(quoted)
                    url = f"https://github.com/o/fb/blob/main/{quoted}"
                    if method == "PUT":
                        if path in fake.files:
                            return self.answer(422, {"message": "sha wasn't supplied"})
                        fake.files[path] = base64.b64decode(body["content"])
                        return self.answer(201, {"content": {"html_url": url}})
                    if method == "GET" and path in fake.files:
                        return self.answer(200, {"html_url": url})
                if method == "POST" and p == "/repos/o/fb/issues":
                    fake.issues.append(body)
                    return self.answer(201, {"number": len(fake.issues)})
                return self.answer(404, {"message": "Not Found"})

            def do_GET(self):
                self.handle_any("GET")

            def do_POST(self):
                self.handle_any("POST")

            def do_PUT(self):
                self.handle_any("PUT")

        self.srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.api = f"http://127.0.0.1:{self.srv.server_address[1]}"

    def close(self):
        self.srv.shutdown()


class CheckTests(unittest.TestCase):
    def test_a_good_message_passes(self):
        r = wf.check(message(files=[{"name": "shot.png", "data": B64(PNG)}, {"name": "log.txt", "data": B64(b"line 1\n")}]))
        self.assertEqual(r["kind"], "bug")
        self.assertEqual([f["type"] for f in r["files"]], ["image/png", "text/plain"])
        self.assertEqual(r["diagnostics"]["clis"], {"claude": "2.1.310 (Claude Code)", "codex": None})

    def test_refusals(self):
        bad = [
            (message(v=0), 400),
            (message(kind="spam"), 400),
            (message(rating=True), 400),
            (message(rating=6), 400),
            (message(message="   "), 400),
            (message(message="x" * 10_001), 400),
            (message(email="not an email"), 400),
            (message(files=[{"name": "a.png", "data": B64(PNG)}] * 6), 400),
            (message(files=[{"name": "setup.exe", "data": B64(b"MZ\x90\x00")}]), 415),
            (message(files=[{"name": "logo.svg", "data": B64(b"<svg onload=alert(1)>")}]), 415),
            (message(files=[{"name": "notes.txt", "data": B64(b"\xff\xfe\x00bad")}]), 415),
            (message(files=[{"name": "fake.zip", "data": B64(b"not a zip")}]), 415),
            (message(files=[{"name": "big.png", "data": B64(PNG + b"\x00" * (10 * 1024 * 1024))}]), 413),
            (message(files=[{"name": "x.png", "data": "!!!"}]), 400),
            ("just a string", 400),
        ]
        for payload, status in bad:
            with self.assertRaises(wf.Refused) as e:
                wf.check(payload)
            self.assertEqual(e.exception.status, status, payload if isinstance(payload, str) else {k: str(v)[:40] for k, v in payload.items()})

    def test_names_are_cleaned_and_unique(self):
        r = wf.check(message(files=[
            {"name": "../../etc/a.png", "data": B64(PNG)},
            {"name": "a.png", "data": B64(PNG)},
            {"name": "A.png", "data": B64(PNG)},
        ]))
        self.assertEqual([f["name"] for f in r["files"]], ["a.png", "a (2).png", "A (3).png"])
        self.assertEqual(wf.clean_name(".hidden#1?.txt"), "hidden1.txt")
        self.assertEqual(len(wf.clean_name("x" * 300 + ".png")), 104)

    def test_the_issue_is_plain_text(self):
        r = wf.check(message(message="Hi @octocat see #1\n```\ncode\n```\n![x](https://evil.example/p.png)", email="a|b@x.io"))
        r.update(id="20261207-120000-abcdef", received="2026-12-07 12:00 UTC")
        body = wf.issue_body(r, [])
        # The message sits in a fence longer than the one inside it.
        self.assertIn("````text\nHi @octocat", body)
        self.assertIn("p.png)\n````\n", body)
        self.assertIn("**Reply to:** `a/b@x.io`", body)
        self.assertIn("| `claude` | `2.1.310 (Claude Code)` |", body)
        self.assertIn("| `codex` | not found |", body)
        self.assertEqual(wf.issue_title(r), "Bug: Hi @octocat see #1")
        self.assertEqual(wf.issue_labels(r), ["bug", "rating: 4"])
        r["diagnostics"] = None
        r["rating"] = None
        self.assertIn("left out the technical info", wf.issue_body(r, []))
        self.assertEqual(wf.issue_labels(r), ["bug"])

    def test_rate_limits(self):
        now = [1_800_000_000.0]
        lim = wf.Limiter(per_client=2, window=600, per_day=3, clock=lambda: now[0])
        lim.allow("1.1.1.1")
        lim.allow("1.1.1.1")
        with self.assertRaises(wf.Refused):
            lim.allow("1.1.1.1")
        lim.allow("2.2.2.2")
        with self.assertRaises(wf.Refused) as e:
            lim.allow("3.3.3.3")
        self.assertIn("full for today", e.exception.message)
        now[0] += 86_400
        lim.allow("1.1.1.1")


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.gh = FakeGitHub()
        self.dir = tempfile.mkdtemp()
        self.spool = wf.Spool(os.path.join(self.dir, "spool"))
        self.github = wf.GitHub("tok", "o/fb", self.gh.api)
        self.deliverer = wf.Deliverer(self.github, self.spool)
        self.app = wf.App(self.spool, None, wf.Limiter(per_client=3))
        self.srv = wf.make_server(0, self.app)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.port = self.srv.server_address[1]

    def tearDown(self):
        self.srv.shutdown()
        self.srv.server_close()
        self.gh.close()
        shutil.rmtree(self.dir)

    def post(self, payload, headers=None, path="/feedback", client="9.9.9.9"):
        raw = json.dumps(payload).encode()
        h = {"Content-Type": "application/json", "X-Wren-Feedback": "1", "X-Wren-Client": client}
        h.update(headers or {})
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request("POST", path, body=raw, headers={k: v for k, v in h.items() if v is not None})
        r = c.getresponse()
        return r.status, json.loads(r.read())

    def test_delivers_files_and_issue(self):
        status, res = self.post(message(files=[{"name": "shot 1.png", "data": B64(PNG)}, {"name": "wren.log", "data": B64(b"boom\n")}]))
        self.assertEqual(status, 200, res)
        self.assertTrue(res["ok"])
        self.assertEqual(self.spool.ids(), [res["id"]])
        self.assertTrue(self.deliverer.round())
        self.assertEqual(self.spool.ids(), [])
        issue = self.gh.issues[0]
        self.assertEqual(issue["title"], "Bug: The pane froze after I pressed Stop.")
        self.assertEqual(issue["labels"], ["bug", "rating: 4"])
        month = res["id"][:4] + "-" + res["id"][4:6]
        self.assertEqual(self.gh.files[f"feedback/{month}/{res['id']}/shot 1.png"], PNG)
        self.assertIn(f"![shot 1.png](https://github.com/o/fb/blob/main/feedback/{month}/{res['id']}/shot%201.png?raw=true)", issue["body"])
        self.assertIn("- [wren.log](", issue["body"])
        self.assertEqual(len(self.gh.labels), len(wf.LABELS))
        self.assertTrue(all(c[3] == "Bearer tok" for c in self.gh.calls))
        # spool files are private
        status, res = self.post(message())
        self.assertEqual(os.stat(self.spool.path(res["id"])).st_mode & 0o777, 0o600)

    def test_never_delivers_to_a_public_repo(self):
        self.gh.private = False
        self.post(message())
        self.assertFalse(self.deliverer.round())
        self.assertEqual(self.gh.issues, [])
        self.assertEqual(len(self.spool.ids()), 1)

    def test_keeps_messages_while_github_is_down(self):
        self.post(message(files=[{"name": "a.png", "data": B64(PNG)}]))
        self.gh.down = True
        self.assertFalse(self.deliverer.round())
        self.assertEqual(len(self.spool.ids()), 1)
        self.gh.down = False
        self.assertTrue(self.deliverer.round())
        self.assertEqual(len(self.gh.issues), 1)

    def test_a_retry_reuses_files_already_uploaded(self):
        status, res = self.post(message(files=[{"name": "a.png", "data": B64(PNG)}]))
        record = self.spool.load(res["id"])
        month = res["id"][:4] + "-" + res["id"][4:6]
        self.gh.files[f"feedback/{month}/{res['id']}/a.png"] = PNG  # uploaded before a crash
        self.assertTrue(self.deliverer.round())
        self.assertIn("a.png?raw=true", self.gh.issues[0]["body"])
        self.assertEqual(record["id"], res["id"])

    def test_http_refusals(self):
        self.assertEqual(self.post(message(), headers={"X-Wren-Feedback": None})[0], 400)
        self.assertEqual(self.post(message(), headers={"Content-Type": "text/plain"})[0], 400)
        self.assertEqual(self.post(message(), path="/other")[0], 404)
        status, res = self.post(message(kind="nope"), client="8.8.8.8")
        self.assertEqual(status, 400)
        self.assertIn("Bug, Idea", res["error"])
        for _ in range(2):
            self.assertEqual(self.post(message(), client="7.7.7.7")[0], 200)
        self.assertEqual(self.post(message(), client="7.7.7.7")[0], 200)
        status, res = self.post(message(), client="7.7.7.7")
        self.assertEqual(status, 429)
        self.assertIn("short time", res["error"])
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request("GET", "/health")
        self.assertEqual(c.getresponse().status, 200)

    def test_too_large_is_refused_before_reading(self):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.putrequest("POST", "/feedback")
        c.putheader("Content-Type", "application/json")
        c.putheader("X-Wren-Feedback", "1")
        c.putheader("Content-Length", str(wf.MAX_BODY + 1))
        c.endheaders()
        r = c.getresponse()
        self.assertEqual(r.status, 413)

    def test_the_service_starts_and_drains_the_spool(self):
        # Deliverer thread: a message received while it runs is delivered without a manual round.
        self.app.deliverer = self.deliverer
        self.deliverer.start()
        self.post(message())
        for _ in range(100):
            if self.gh.issues:
                break
            time.sleep(0.05)
        self.assertEqual(len(self.gh.issues), 1)


if __name__ == "__main__":
    unittest.main()
