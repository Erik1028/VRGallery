"""The Cyber look (Settings > Appearance > Look), after OrbitOverlay's Cyber style.

OrbitOverlay's sci-fi HUD (src/Gfx/Cyber.cs there), brought to the photo album:
near-black surfaces; cards and thumbnails with their top-left and bottom-right
corners CUT instead of rounded, and a thin dark-red outline; captions as YELLOW
TAGS -- black monospace capitals on a yellow label with a slanted right end;
titles and values in Bahnschrift's condensed widths; cyan for what is picked,
on or live. The palette is sampled from Orbit's, so the two apps sit side by
side as one family.

Like the Windows 95 look it is applied once, at start-up, before anything is
built (app.py), and a change asks to restart. Unlike it, every page keeps its
Modern layout: Cyber swaps the token layer -- style.PAL, the accent, the type --
and three shapes:

  * QPainterPath.addRoundedRect / QPainter.drawRoundedRect cut corners, so
    every surface the app paints by hand (grid tiles, cards in the Worlds and
    People grids, the title-bar pill, chips) takes the HUD's shape with no
    change at its call site. A round thing -- a radius of half its side -- is
    left round: the dots and avatars stay dots.
  * the stylesheet loses its radii (QSS cannot cut a corner), and frames
    named Card and Sidebar are painted here instead, cut.
  * a SectionLabel or a CardTitle is drawn as a yellow tag.
"""
import re

from PySide6.QtCore import QEvent, QObject, QPointF, QRect, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QFontDatabase, QPainter, QPainterPath, QPen, QPolygonF
from PySide6.QtWidgets import QLabel, QWidget

# ---- the palette (OrbitOverlay's CyberHud, sampled from Erik's concept) ----
PAGE = "#0b0a0c"        # the ground
PANEL = "#0f0e11"       # the sidebar's console
CARD = "#141216"        # a card
CARD2 = "#1b191d"       # a raised surface: a field, a key, a chip
CARD3 = "#27242a"       # hover, the picked row
EDGE = "#5c3033"        # a card's thin dark-red outline
LINE = "#3b2d30"        # a divider, a field's outline
YELLOW = "#f2e34b"      # caption tags, bars, the stars
CYAN = "#7de8ee"        # what is picked, on or live
CYAN_DIM = "#3d8288"    # an outline that is lit but not picked
RED = "#ec5e52"         # danger
WHITE = "#efece2"       # titles, values
GREY = "#9c978e"        # notes, names
FAINT = "#6e6862"       # what is barely there (a shade up from Orbit's #56514d:
                        # here it carries text at 11 px, not just empty bars)
INK = "#0b0a0c"         # dark text on yellow / cyan

PAL = {
    "bg": PAGE, "sidebar": PANEL, "surface": CARD, "surface2": CARD2,
    "hover": CARD3, "border": LINE, "border2": EDGE, "text": WHITE,
    "dim": GREY, "faint": FAINT, "star": YELLOW, "danger": RED, "ok": CYAN,
}
ACCENT = {"a": CYAN, "b": CYAN, "label": "Cyan"}

# ---- type: resolved against the fonts this PC has (apply) ----
DISPLAY = "Bahnschrift Condensed"       # titles, values
TEXT = "Bahnschrift SemiCondensed"      # everything else
MONO = "Cascadia Mono"                  # tags, notes, units

TAG_PAD_L, TAG_PAD_R, TAG_SLANT = 6, 14, 7
CARD_TL, CARD_BR = 5, 11                # a card's cuts
PANEL_CUT = 14                          # the sidebar's four


def resolve_fonts(families=None):
    """Fall back where a font is missing: Bahnschrift ships with Windows 10 and
    11, Cascadia Mono with Windows Terminal -- Consolas is everywhere."""
    global DISPLAY, TEXT, MONO
    have = set(QFontDatabase.families() if families is None else families)
    if DISPLAY not in have:
        DISPLAY = "Bahnschrift" if "Bahnschrift" in have else "Segoe UI"
    if TEXT not in have:
        TEXT = "Bahnschrift" if "Bahnschrift" in have else "Segoe UI"
    if MONO not in have:
        MONO = "Consolas"


# ------------------------------------------------------------------ shapes

def cuts(w, h, radius):
    """The cuts a rounded corner of this radius becomes, as Orbit has it: the
    bottom-right about the radius, the top-left half of that. (0, 0): too small
    to cut, a square corner. This app's radii are smaller than Orbit's (a grid
    tile's is 3 or 6), so a small one cuts deeper -- up to 8 -- or the HUD's
    shape would be a pixel nobody sees."""
    br = min(max(radius * 0.7, min(radius * 1.4, 8.0)), min(w, h) * 0.35)
    if br < 1.5:
        return 0.0, 0.0
    br = round(br * 2) / 2
    tl = round(br) / 2
    return (tl if tl >= 1 else 0.0), br


def cut_polygon(r, tl, br, tr=0.0, bl=0.0):
    """r's outline with its corners cut: top-left tl, bottom-right br (and,
    for a console, top-right tr and bottom-left bl)."""
    x, y, w, h = r.x(), r.y(), r.width(), r.height()
    pts = [QPointF(x + tl, y), QPointF(x + w - tr, y)]
    if tr:
        pts.append(QPointF(x + w, y + tr))
    pts += [QPointF(x + w, y + h - br), QPointF(x + w - br, y + h)]
    if bl:
        pts.append(QPointF(x + bl, y + h))
        pts.append(QPointF(x, y + h - bl))
    else:
        pts.append(QPointF(x, y + h))
    pts.append(QPointF(x, y + tl))
    return QPolygonF(pts)


def _rect_and_radius(a):
    """addRoundedRect / drawRoundedRect's two signatures -> (QRectF, radius, mode)."""
    if isinstance(a[0], (QRect, QRectF)):
        rect, rx, ry = QRectF(a[0]), a[1], a[2]
        mode = a[3] if len(a) > 3 else Qt.AbsoluteSize
    else:
        rect, rx, ry = QRectF(a[0], a[1], a[2], a[3]), a[4], a[5]
        mode = a[6] if len(a) > 6 else Qt.AbsoluteSize
    r = min(rx, ry)
    if mode == Qt.RelativeSize:
        r = r / 100.0 * min(rect.width(), rect.height()) / 2.0
    return rect, r


def _cut_path(path, rect, radius):
    w, h = rect.width(), rect.height()
    if radius * 2 >= min(w, h) - 1 and abs(w - h) < 1:
        path.addEllipse(rect)                 # a dot stays a dot
        return
    tl, br = cuts(w, h, radius)
    if not br:
        path.addRect(rect)
        return
    path.addPolygon(cut_polygon(rect, tl, br))
    path.closeSubpath()


_PATCHED = False


def _cut_everything():
    global _PATCHED
    if _PATCHED:
        return
    _PATCHED = True

    def add_rounded(self, *a, **_kw):
        rect, radius = _rect_and_radius(a)
        _cut_path(self, rect, radius)

    def draw_rounded(self, *a, **_kw):
        rect, radius = _rect_and_radius(a)
        path = QPainterPath()
        _cut_path(path, rect, radius)
        self.drawPath(path)

    QPainterPath.addRoundedRect = add_rounded
    QPainter.drawRoundedRect = draw_rounded

    real_set = QWidget.setStyleSheet

    def set_style_sheet(self, css):
        if css and self.objectName() in ("SectionLabel", "CardTitle"):
            # a caption given its own colour (the live one, in "ok") wears it
            # as the TAG's colour; its letters stay ink on it
            m = _COLOR.search(css)
            if m:
                self.setProperty("cyberTag", m.group(1).strip())
                css = _COLOR.sub("", css)
        return real_set(self, cyber_css(css))

    QWidget.setStyleSheet = set_style_sheet


_RADIUS = re.compile(r"border(-top|-bottom)?(-left|-right)?-radius\s*:\s*[^;}]+;?")
_COLOR = re.compile(r"(?<![-\w])color\s*:\s*([^;}]+);?")


def cyber_css(css):
    """A stylesheet written for the Modern look, in this one: square (the
    corners that matter are cut by hand)."""
    return _RADIUS.sub("", css) if css else css


# ------------------------------------------------------------------ painting

def tag(p, x, y, text, font, fill=YELLOW, ink=INK, h=None):
    """A caption tag: a yellow label, black monospace capitals, its right end
    slanted. -> its width."""
    p.save()
    p.setFont(font)
    fm = p.fontMetrics()
    h = h or fm.height() + 4
    w = TAG_PAD_L + fm.horizontalAdvance(text) + TAG_PAD_R
    p.setRenderHint(QPainter.Antialiasing, True)
    p.setPen(Qt.NoPen)
    p.setBrush(QColor(fill))
    p.drawPolygon(QPolygonF([QPointF(x, y), QPointF(x + w, y),
                             QPointF(x + w - TAG_SLANT, y + h), QPointF(x, y + h)]))
    p.setPen(QColor(ink))
    p.drawText(QRectF(x + TAG_PAD_L, y, w, h), Qt.AlignLeft | Qt.AlignVCenter, text)
    p.restore()
    return w


def card(p, r, fill=CARD, edge=EDGE, tl=CARD_TL, br=CARD_BR):
    """A card: its fill, cut top-left and bottom-right, a thin outline."""
    p.save()
    p.setRenderHint(QPainter.Antialiasing, True)
    p.setBrush(QColor(fill))
    p.setPen(QPen(QColor(edge), 1.0))
    p.drawPolygon(cut_polygon(QRectF(r).adjusted(0.5, 0.5, -0.5, -0.5), tl, br))
    p.restore()


def console(p, r, fill=PANEL, edge=LINE, cut=PANEL_CUT):
    """A console -- the sidebar: all four corners cut, and the cuts in yellow."""
    rf = QRectF(r).adjusted(0.5, 0.5, -0.5, -0.5)
    p.save()
    p.setRenderHint(QPainter.Antialiasing, True)
    p.setBrush(QColor(fill))
    p.setPen(QPen(QColor(edge), 1.0))
    p.drawPolygon(cut_polygon(rf, cut, cut, cut, cut))
    p.setPen(QPen(QColor(YELLOW), 2.0))
    x0, y0, x1, y1 = rf.left(), rf.top(), rf.right(), rf.bottom()
    for a, b in (((x0, y0 + cut), (x0 + cut, y0)), ((x1 - cut, y0), (x1, y0 + cut)),
                 ((x1, y1 - cut), (x1 - cut, y1)), ((x0 + cut, y1), (x0, y1 - cut))):
        p.drawLine(QPointF(*a), QPointF(*b))
    p.restore()


class _Hud(QObject):
    """Paints what the stylesheet cannot: the cut Card and Sidebar frames and
    the caption tags. Their own stylesheet paints nothing there (qss below)."""

    def eventFilter(self, obj, ev):
        if ev.type() != QEvent.Paint:
            return False
        name = obj.objectName()
        if name in ("SectionLabel", "CardTitle") and isinstance(obj, QLabel):
            self._paint_tag(obj)
        elif name == "Card":
            p = QPainter(obj)
            card(p, obj.rect())
            p.end()
        elif name == "Sidebar":
            p = QPainter(obj)
            console(p, obj.rect())
            p.end()
        return False                        # the widget paints its own text on top

    @staticmethod
    def _paint_tag(lab):
        text = lab.text()
        if not text:
            return
        fm = lab.fontMetrics()
        cr = lab.contentsRect()
        h = fm.height() + 4
        w = TAG_PAD_L + fm.horizontalAdvance(text) + TAG_PAD_R
        y = cr.top() + (cr.height() - h) / 2.0
        if lab.alignment() & Qt.AlignRight:
            x = cr.right() + 1 + TAG_PAD_R - w
        else:
            x = cr.left() - TAG_PAD_L
        fill = lab.property("cyberTag") or YELLOW
        p = QPainter(lab)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(fill))
        p.drawPolygon(QPolygonF([QPointF(x, y), QPointF(x + w, y),
                                 QPointF(x + w - TAG_SLANT, y + h), QPointF(x, y + h)]))
        p.end()


_HUD = None


def apply(app):
    """Fonts and the cut corners, before anything is built."""
    global _HUD
    resolve_fonts()
    f = QFont(TEXT)
    f.setPixelSize(14)
    app.setFont(f)
    _cut_everything()
    _HUD = _Hud(app)
    app.installEventFilter(_HUD)


def mono(px=10, bold=True):
    f = QFont(MONO)
    f.setPixelSize(px)
    f.setBold(bold)
    return f


def display(px=22, bold=True):
    f = QFont(DISPLAY)
    f.setPixelSize(px)
    f.setBold(bold)
    return f


# ------------------------------------------------------------------ the stylesheet

def qss(modern):
    """The Modern stylesheet -- already built with this palette and accent in
    force -- made square, set in Bahnschrift, and the HUD's own rules after it
    (a later rule of the same weight wins)."""
    css = cyber_css(modern).replace(
        "font-family: 'Segoe UI Variable Text', 'Segoe UI';\n    font-size: 13px;",
        f"font-family: '{TEXT}'; font-size: 14px;")
    return css + f"""
/* ---------------- Cyber ---------------- */
#PageHeaderTitle {{
    font-family: '{DISPLAY}'; font-size: 27px; font-weight: 700; letter-spacing: 0.4px;
}}
#PageHeaderSub {{ font-family: '{MONO}'; font-size: 10px; color: {GREY}; }}
#BrandName {{ font-family: '{DISPLAY}'; font-size: 22px; font-weight: 700; }}
#SectionLabel {{
    font-family: '{MONO}'; font-size: 10px; font-weight: 700; color: {INK};
    letter-spacing: 0.4px; padding: 2px {TAG_PAD_R}px 2px {TAG_PAD_L}px;
}}
#CardTitle {{
    font-family: '{MONO}'; font-size: 10px; font-weight: 700; color: {INK};
    letter-spacing: 0.4px; padding: 2px {TAG_PAD_R}px 2px {TAG_PAD_L}px;
}}
#GridStatus, #SidebarStatus {{ font-family: '{MONO}'; font-size: 10px; }}
#Sidebar {{ background: transparent; border: none; }}
#Card {{ background: transparent; border: none; }}
QPushButton#NavBtn {{
    padding: 9px 12px 9px 9px; border-left: 3px solid transparent;
    color: {GREY}; font-size: 15px;
}}
QPushButton#NavBtn:hover {{ background: {CARD2}; color: {WHITE}; }}
QPushButton#NavBtn:checked {{
    background: {CARD3}; color: {WHITE}; border-left: 3px solid {CYAN}; font-weight: 700;
}}
QPushButton#PrimaryBtn {{ background: {CYAN}; color: {INK}; border: none; font-weight: 700; }}
QPushButton#PrimaryBtn:hover {{ background: #a6f2f5; }}
QPushButton#PrimaryBtn:disabled {{ background: {CARD2}; color: {FAINT}; }}
QPushButton#GhostBtn {{ background: {CARD2}; border: 1px solid {LINE}; color: {WHITE}; }}
QPushButton#GhostBtn:hover {{ background: {CARD3}; border-color: {CYAN_DIM}; }}
QPushButton#DangerBtn {{
    background: #2a1215; border: 1px solid #b0403a; color: {RED};
}}
QPushButton#IconBtn:checked {{ background: {CARD3}; border-bottom: 2px solid {CYAN}; }}
QPushButton#PillBtn {{ background: {CARD2}; border: 1px solid {LINE}; color: {GREY}; }}
QPushButton#PillBtn:hover {{ background: {CARD3}; color: {WHITE}; border-color: {CYAN_DIM}; }}
QPushButton#PillBtn:checked {{ background: {CYAN}; border-color: {CYAN}; color: {INK}; }}
QPushButton#PillBtn:checked:hover {{ background: #a6f2f5; color: {INK}; }}
#SegCtl {{ background: {CARD}; border: 1px solid {LINE}; }}
#SegCtl QPushButton#PillBtn {{ background: transparent; border: none; }}
#SegCtl QPushButton#PillBtn:checked {{ background: {CYAN}; color: {INK}; }}
#SegCtl QPushButton#PillBtn:checked:hover {{ background: #a6f2f5; color: {INK}; }}
QPushButton#LinkBtn {{ color: {CYAN}; }}
QPushButton#LinkBtn:hover {{ color: {YELLOW}; }}
QLineEdit, QComboBox, QSpinBox {{ background: {CARD2}; border-color: {LINE}; }}
QLineEdit#SearchBox {{ background: {CARD2}; border-color: {LINE}; }}
QLineEdit:focus, QLineEdit#SearchBox:focus, QSpinBox:focus {{ border-color: {CYAN}; }}
QComboBox QAbstractItemView {{ background: {CARD}; border: 1px solid {EDGE}; }}
QCheckBox::indicator:checked {{ background: {CYAN}; border-color: {CYAN}; }}
QSlider::groove:horizontal {{ background: {CARD3}; }}
QSlider::sub-page:horizontal {{ background: {CYAN}; }}
QSlider::handle:horizontal {{ width: 8px; margin: -6px 0; background: {WHITE}; }}
QScrollBar:vertical {{ width: 8px; }}
QScrollBar::handle:vertical {{ background: {LINE}; }}
QScrollBar::handle:vertical:hover {{ background: {CYAN_DIM}; }}
QScrollBar::handle:horizontal {{ background: {LINE}; }}
QScrollBar::handle:horizontal:hover {{ background: {CYAN_DIM}; }}
QMenu {{ background: {CARD}; border: 1px solid {EDGE}; }}
QMenu::item:selected {{ background: {CARD3}; color: {CYAN}; }}
QToolTip {{ background: {CARD}; color: {WHITE}; border: 1px solid {CYAN_DIM}; }}
#LightboxPanel {{ background: {PANEL}; border-left: 1px solid {EDGE}; }}
#LbTitle {{ font-family: '{DISPLAY}'; font-size: 18px; font-weight: 700; }}
#LbKey {{ font-family: '{MONO}'; font-size: 10px; }}
QPushButton#Chip {{ background: {CARD2}; border: 1px solid {LINE}; }}
QPushButton#Chip:hover {{ border-color: {CYAN}; color: {CYAN}; }}
QPushButton#ChipSelf {{ background: #12292b; border: 1px solid {CYAN_DIM}; color: {CYAN}; }}
#SelBar, #Toast {{ background: {CARD}; border: 1px solid {EDGE}; }}
QProgressBar {{ background: {CARD3}; }}
QProgressBar::chunk {{ background: {YELLOW}; }}
"""
