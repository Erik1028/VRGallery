"""Renders the iPhone app icon and the in-app logo from the desktop app's own mark
(vrgallery/icons.py: app_mark_svg -- the one drawing the taskbar icon and the
sidebar logo come from too).

iOS masks the icon into its own squircle, so the icon is full-bleed: the tile's
rounded corners are squared off and there is no alpha. The in-app logo keeps them.
Run (from the repo root, with the desktop app's Python):
    python ios/tools/make_ios_icon.py
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, ROOT)
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QByteArray, QRectF, Qt          # noqa: E402
from PySide6.QtGui import QGuiApplication, QImage, QPainter  # noqa: E402
from PySide6.QtSvg import QSvgRenderer                     # noqa: E402

from vrgallery import icons                                # noqa: E402

ASSETS = os.path.join(ROOT, "ios", "VRGallery", "Assets.xcassets")


def render(svg, px, opaque):
    img = QImage(px, px, QImage.Format_ARGB32)
    img.fill(Qt.transparent)
    p = QPainter(img)
    p.setRenderHint(QPainter.Antialiasing, True)
    QSvgRenderer(QByteArray(svg.encode("utf-8"))).render(p, QRectF(0, 0, px, px))
    p.end()
    if opaque:
        img = img.convertToFormat(QImage.Format_RGB32)
    return img


def main():
    QGuiApplication(sys.argv[:1])
    svg = icons.app_mark_svg(detail=True)
    full = svg.replace('rx="58"', 'rx="0"')
    assert full != svg, "the tile's corner radius moved: update make_ios_icon.py"
    icon_dir = os.path.join(ASSETS, "AppIcon.appiconset")
    logo_dir = os.path.join(ASSETS, "Logo.imageset")
    os.makedirs(icon_dir, exist_ok=True)
    os.makedirs(logo_dir, exist_ok=True)
    render(full, 1024, True).save(os.path.join(icon_dir, "icon-1024.png"))
    render(svg, 288, False).save(os.path.join(logo_dir, "logo.png"))
    print("wrote", icon_dir, logo_dir)


if __name__ == "__main__":
    main()
