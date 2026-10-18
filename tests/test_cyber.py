"""The Cyber look (Settings > Appearance > Look; see vrgallery/cyber.py).

Like the Windows 95 look it patches process-wide things at start-up
(QPainterPath.addRoundedRect, QPainter.drawRoundedRect, QWidget.setStyleSheet),
so the window is built in a CHILD process: applied here, the cut corners would
leak into every test after this one. The pure parts are tested in-process --
importing cyber.py changes nothing until apply() is called.
"""
import json
import os
import subprocess
import sys
import textwrap

import pytest

pytest.importorskip("PySide6")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def test_a_corner_is_cut_the_way_orbit_cuts_it():
    from vrgallery import cyber
    tl, br = cyber.cuts(200, 120, 14)
    assert br == 10.0 and tl == 5.0, "a card's radius: bottom-right about it, top-left half"
    tl, br = cyber.cuts(140, 140, 3)
    assert br >= 4, "a grid tile's small radius must still cut a corner you can see"
    assert cyber.cuts(4, 4, 6) == (0.0, 0.0), "too small to cut: square"


def test_a_modern_stylesheet_is_made_square_and_keeps_the_rest():
    from vrgallery import cyber
    out = cyber.cyber_css("QFrame#X { background:#111; border-radius: 10px;"
                          " border-top-left-radius:4px; color: red; }")
    assert "radius" not in out
    assert "background:#111" in out and "color: red" in out


def test_missing_fonts_fall_back_to_what_windows_always_has():
    from vrgallery import cyber
    saved = (cyber.DISPLAY, cyber.TEXT, cyber.MONO)
    try:
        cyber.resolve_fonts(["Segoe UI", "Consolas"])
        assert (cyber.DISPLAY, cyber.TEXT, cyber.MONO) == ("Segoe UI", "Segoe UI", "Consolas")
    finally:
        cyber.DISPLAY, cyber.TEXT, cyber.MONO = saved


CHILD = textwrap.dedent(r'''
    import json, os, sys
    sys.path.insert(0, ROOT)
    from vrgallery import paths
    paths.set_appdir(LIB)
    paths.ensure_dirs()
    from PySide6.QtCore import QPointF, QRectF
    from PySide6.QtGui import QPainterPath
    from PySide6.QtWidgets import QApplication, QLabel, QPushButton
    app = QApplication([])
    from vrgallery import cyber, style
    from vrgallery.config import Config
    from vrgallery.db import Database
    cfg = Config()
    cfg.set("onboarded", True, save=False)
    cfg.set("check_updates", False, save=False)
    cfg.set("api_enabled", False, save=False)
    cfg.set("skin", "cyber", save=False)
    # exactly what app.py does with a saved "cyber"
    style.set_cyber(True)
    cyber.apply(app)
    style.apply_palette("ember")
    app.setStyleSheet(style.build_qss("orchid"))
    from vrgallery.mainwindow import MainWindow
    win = MainWindow(app, cfg, Database(), auto_index=False)
    win.resize(1200, 800)
    win.show()
    for _ in range(30):
        app.processEvents()
    out = {}
    out["bg"] = style.PAL["bg"]
    out["accent"] = style.accent("orchid")["a"]
    out["saved_accent"] = style.saved_accent("orchid")["a"]
    out["square_window"] = style.square()
    p = QPainterPath()
    p.addRoundedRect(QRectF(0, 0, 100, 60), 10, 10)
    out["card_cut_br"] = not p.contains(QPointF(99.5, 59.5))
    out["card_keeps_tr"] = p.contains(QPointF(99, 1))
    dot = QPainterPath()
    dot.addRoundedRect(QRectF(0, 0, 20, 20), 10, 10)
    out["dot_stays_round"] = not dot.contains(QPointF(1, 10.0 + 9.6)) and dot.contains(QPointF(10, 19))
    lab = QLabel("x")
    lab.setStyleSheet("border-radius: 8px; font-size: 13px;")
    out["inline_css"] = lab.styleSheet()
    live = QLabel("RIGHT NOW")
    live.setObjectName("SectionLabel")
    live.setStyleSheet("color:%s;" % style.PAL["ok"])
    out["live_tag"] = live.property("cyberTag")
    cap = QLabel("WHERE YOU MEET")
    cap.setObjectName("SectionLabel")
    cap.resize(300, 30)
    cap.show()
    app.processEvents()
    img = cap.grab().toImage()
    out["tag_pixel"] = img.pixelColor(3, img.height() // 2).name()
    from PySide6.QtCore import QEventLoop, QTimer
    def settle(ms):
        loop = QEventLoop()
        QTimer.singleShot(ms, loop.quit)
        loop.exec()
    def yellow(img):
        return sum(1 for x in range(0, img.width(), 2) for y in range(0, img.height(), 2)
                   if img.pixelColor(x, y).name() == cyber.YELLOW)
    anim = QLabel("A CAPTION COMING UP")
    anim.setObjectName("SectionLabel")
    anim.resize(320, 30)
    anim.show()
    app.processEvents()
    early = yellow(anim.grab().toImage())
    settle(900)
    out["tag_wipes_in"] = early < yellow(anim.grab().toImage())
    out["clock_idle"] = cyber.clock().running() == 0
    win.activate("settings")
    app.processEvents()
    out["looks"] = [b.text() for _k, b in win.page_settings._skins]
    out["pickers_off"] = not any(d.isEnabled() for _k, d in
                                 win.page_settings._dots + win.page_settings._themes)
    win._quitting = True
    win.close()
    print("RESULT " + json.dumps(out))
''')


@pytest.fixture(scope="module")
def cyber_window(tmp_path_factory):
    lib = str(tmp_path_factory.mktemp("cyberlib"))
    code = "ROOT = %r\nLIB = %r\n" % (ROOT, lib) + CHILD
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen", PYTHONIOENCODING="utf-8")
    r = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True,
                       env=env, timeout=120, encoding="utf-8")
    line = [l for l in r.stdout.splitlines() if l.startswith("RESULT ")]
    assert line, "the Cyber window did not build:\n" + r.stdout + r.stderr
    return json.loads(line[-1][len("RESULT "):])


def test_cyber_has_its_own_palette_whatever_theme_and_accent_are_saved(cyber_window):
    from vrgallery import cyber
    assert cyber_window["bg"] == cyber.PAGE
    assert cyber_window["accent"] == cyber.CYAN
    assert cyber_window["saved_accent"] != cyber.CYAN, "exports keep the chosen accent"
    assert cyber_window["square_window"]


def test_rounded_shapes_are_cut_and_dots_stay_round(cyber_window):
    assert cyber_window["card_cut_br"], "the bottom-right corner was not cut"
    assert cyber_window["card_keeps_tr"], "the top-right corner is square, not cut"
    assert cyber_window["dot_stays_round"]


def test_inline_stylesheets_lose_their_radius(cyber_window):
    assert "radius" not in cyber_window["inline_css"]
    assert "font-size: 13px" in cyber_window["inline_css"]


def test_a_caption_is_a_yellow_tag_and_a_coloured_one_wears_its_colour(cyber_window):
    from vrgallery import cyber
    assert cyber_window["tag_pixel"] == cyber.YELLOW
    assert cyber_window["live_tag"] == cyber.CYAN


def test_settings_offers_three_looks_and_parks_the_colour_pickers(cyber_window):
    assert cyber_window["looks"] == ["Modern", "Windows 95", "Cyber"]
    assert cyber_window["pickers_off"]


def test_a_caption_wipes_in_and_the_clock_then_sleeps(cyber_window):
    """The motion runs on one timer, and only while something moves: an idle
    window must not wake sixty times a second."""
    assert cyber_window["tag_wipes_in"]
    assert cyber_window["clock_idle"]
