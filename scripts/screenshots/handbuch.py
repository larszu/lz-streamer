#!/usr/bin/env python3
"""Screenshots für das Handbuch (docs/handbuch/bilder/) aus der echten Weboberfläche.

Startet wie aufnehmen.py einen eigenen lz-streamer mit leerer Konfiguration in einem
temporären Ordner (Port 4292, OSC 4293), ohne Autostart, damit der Schnellstart offen ist.
Playwright fotografiert im Hellmodus (ausdrücklich gesetzt, Headless-Chrome meldet sonst
„dunkel“) mit 1440 px Breite: Schnellstart, Erweitert, Empfangen, Verwaltung und den
Schnellstart auf Englisch. Den laufenden Betrieb zeigt docs/screenshots/betrieb.png
(scripts/screenshots/aufnehmen.py).

    cargo build --release
    python3 -m venv /tmp/lz-shots && /tmp/lz-shots/bin/pip install playwright pillow
    /tmp/lz-shots/bin/python -m playwright install chromium-headless-shell
    /tmp/lz-shots/bin/python scripts/screenshots/handbuch.py

Pillow reduziert die Bilder auf 256 Farben, damit das Repo klein bleibt.
"""
import os
import subprocess
import tempfile
import time
import urllib.request

from PIL import Image
from playwright.sync_api import sync_playwright

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(REPO, "docs", "handbuch", "bilder")
PORT = 4292
URL = f"http://127.0.0.1:{PORT}/"


def klein(pfad):
    bild = Image.open(pfad).convert("RGB")
    bild.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(pfad, optimize=True)


def aufnahme(page, name, ganz=False):
    page.wait_for_timeout(2500)
    pfad = os.path.join(OUT, name)
    page.screenshot(path=pfad, full_page=ganz)
    klein(pfad)
    print("  ", name, os.path.getsize(pfad) // 1024, "KiB")


def main():
    tmp = tempfile.mkdtemp(prefix="lz-streamer-handbuch-")
    proc = subprocess.Popen(
        [os.path.join(REPO, "target", "release", "lz-streamer"), "serve", "--port", str(PORT),
         "--config", os.path.join(tmp, "config.json"), "--osc", "127.0.0.1:4293"],
        stdout=open(os.path.join(tmp, "log.txt"), "w"), stderr=subprocess.STDOUT)
    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(URL, timeout=1)
                break
            except Exception:
                time.sleep(0.5)
        time.sleep(3)  # Eingangsvorschau anlaufen lassen
        os.makedirs(OUT, exist_ok=True)
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_page(viewport={"width": 1440, "height": 900}, color_scheme="light", locale="de-DE")
            page.goto(URL)
            page.wait_for_timeout(6000)
            aufnahme(page, "schnellstart.png")
            page.click("#mode-advanced")
            page.locator("#enc-form").scroll_into_view_if_needed()
            aufnahme(page, "erweitert-ausgabe.png")
            page.evaluate("window.scrollTo(0, 0)")
            page.click("[data-view=verwaltung]")
            aufnahme(page, "verwaltung.png")
            page.click("[data-view=betrieb]")
            page.click("[data-role=decoder]")
            page.wait_for_timeout(4000)
            aufnahme(page, "empfangen.png")
            page.click("[data-role=encoder]")
            page.wait_for_timeout(4000)
            page.close()
            page = browser.new_page(viewport={"width": 1440, "height": 900}, color_scheme="light", locale="en-US")
            page.add_init_script("localStorage.setItem('language', 'en')")
            page.goto(URL)
            page.wait_for_timeout(6000)
            aufnahme(page, "quick-start-en.png")
            browser.close()
    finally:
        proc.terminate()
        proc.wait(timeout=10)


if __name__ == "__main__":
    main()
