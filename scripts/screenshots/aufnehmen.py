#!/usr/bin/env python3
"""Screenshots der Weboberfläche für README und zumpelars.de neu aufnehmen.

Startet einen eigenen lz-streamer mit leerer Konfiguration in einem
temporären Ordner (Port 4290, OSC 4291) – die echte Konfiguration mit
Passwörtern bleibt unberührt. Der Kanal sendet das Testbild und wartet als
SRT-Listener; dann fotografiert Playwright die Seite „Betrieb“ hell und dunkel.

    cargo build --release
    python3 -m venv /tmp/lz-shots && /tmp/lz-shots/bin/pip install playwright
    /tmp/lz-shots/bin/python -m playwright install chromium-headless-shell
    /tmp/lz-shots/bin/python scripts/screenshots/aufnehmen.py

Ergebnis: docs/screenshots/betrieb.png (hell), betrieb-dark.png (dunkel).
"""
import os
import subprocess
import tempfile
import time
import urllib.request

from playwright.sync_api import sync_playwright

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(REPO, "docs", "screenshots")
PORT = 4290
URL = f"http://127.0.0.1:{PORT}/"


def main():
    tmp = tempfile.mkdtemp(prefix="lz-streamer-shots-")
    proc = subprocess.Popen(
        [os.path.join(REPO, "target", "release", "lz-streamer"), "serve", "--port", str(PORT),
         "--config", os.path.join(tmp, "config.json"), "--osc", "127.0.0.1:4291", "--autostart"],
        stdout=open(os.path.join(tmp, "log.txt"), "w"), stderr=subprocess.STDOUT)
    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(URL, timeout=1)
                break
            except Exception:
                time.sleep(0.5)
        time.sleep(6)  # Kanal anlaufen lassen: Vorschaubild, Bitrate, Bilder/s
        os.makedirs(OUT, exist_ok=True)
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            for scheme, name in (("light", "betrieb.png"), ("dark", "betrieb-dark.png")):
                page = browser.new_page(viewport={"width": 1440, "height": 900}, color_scheme=scheme, locale="de-DE")
                page.goto(URL)
                page.wait_for_timeout(8000)
                page.screenshot(path=os.path.join(OUT, name))
                print("  ", name)
            browser.close()
    finally:
        proc.terminate()
        proc.wait(timeout=10)


if __name__ == "__main__":
    main()
