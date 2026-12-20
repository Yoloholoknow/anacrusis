#!/usr/bin/env python
"""Run a browser suite against the built UI (dist) in sample-data mode.

    ~/.venvs/playwright/bin/python e2e/run.py <suite> [...]

A suite is e2e/suites/<name>.py with `def run(app)`, where `app` is an
`App` below. One browser per suite. Any console error, uncaught exception or
request leaving localhost fails the suite. Run `npm run build` first.
"""

import functools
import http.server
import importlib.util
import json
import os
import pathlib
import sys
import tempfile
import threading
import traceback
import urllib.parse

from playwright.sync_api import expect, sync_playwright

ROOT = pathlib.Path(__file__).resolve().parent
DIST = ROOT.parent / "dist"
SUITES = ROOT / "suites"
# The same policy the app ships with, so a violation shows up here first.
CSP = json.loads((ROOT.parent / "src-tauri/tauri.conf.json").read_text())["app"]["security"]["csp"]


class Handler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Content-Security-Policy", CSP)
        super().end_headers()

    def log_message(self, *args):
        pass


class App:
    def __init__(self, page, base_url, shots):
        self.page = page
        self.base_url = base_url
        self.shots = shots
        self.expect = expect
        self.errors = []
        page.set_default_timeout(5000)
        page.on("console", lambda m: m.type == "error" and self.errors.append(f"console: {m.text}"))
        page.on("pageerror", lambda e: self.errors.append(f"uncaught: {e}"))
        page.on("request", self._check_request)

    def _check_request(self, request):
        url = request.url
        if not url.startswith((self.base_url, "data:", "blob:")):
            self.errors.append(f"left localhost: {url}")

    def open(self, width=1280, height=800, **params):
        """Loads the app with the mock URL params (view, t, paused, scenario, uri)."""
        self.page.set_viewport_size({"width": width, "height": height})
        query = urllib.parse.urlencode(params)
        self.page.goto(f"{self.base_url}/index.html?{query}")
        return self.page

    def shot(self, name):
        self.page.screenshot(path=str(self.shots / f"{name}.png"))


def run_suite(name, base_url, out):
    spec = importlib.util.spec_from_file_location(f"suite_{name}", SUITES / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    shots = out / name
    shots.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as p:
        browser = p.chromium.launch(args=["--no-sandbox", "--single-process", "--disable-gpu"])
        app = App(browser.new_page(), base_url, shots)
        try:
            module.run(app)
        except Exception:
            traceback.print_exc()
            app.errors.append("suite raised")
            app.shot("failure")
        browser.close()
    for error in app.errors:
        print(f"  {error}")
    print(f"{'FAIL' if app.errors else 'PASS'} {name} (screenshots: {shots})")
    return not app.errors


def main(names):
    available = sorted(p.stem for p in SUITES.glob("*.py"))
    unknown = [n for n in names if n not in available]
    if unknown or not names:
        sys.exit(f"usage: run.py <suite> [...]; suites: {', '.join(available)}")
    if not (DIST / "index.html").is_file():
        sys.exit("dist is missing: run `npm run build` at the repository root first")
    out = pathlib.Path(os.environ.get("E2E_OUTPUT") or tempfile.gettempdir()) / "e2e"
    handler = functools.partial(Handler, directory=str(DIST))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base_url = f"http://127.0.0.1:{server.server_address[1]}"
    results = [run_suite(n, base_url, out) for n in names]
    server.shutdown()
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main(sys.argv[1:])
