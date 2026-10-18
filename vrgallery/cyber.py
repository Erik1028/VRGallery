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
import random
import re
import time

from PySide6.QtCore import QEvent, QObject, QPointF, QRect, QRectF, Qt, QTimer
from PySide6.QtGui import (QColor, QFont, QFontDatabase, QLinearGradient, QPainter, QPainterPath,
                           QPen, QPixmap, QPolygonF, QRadialGradient)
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
    """addRoundedRect / drawRoundedRect's two signatures -> (QRectF, radius)."""
    if len(a) == 3 and type(a[0]) is QRectF:        # nearly every call: be quick
        return a[0], min(a[1], a[2])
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


_SHAPES = {}


def _shape(w, h, radius):
    """The cut outline of a w x h box at the origin, built once per size.

    Every grid tile of every frame that clips or fades asks for one; building
    the polygon in Python each time made a scrolled frame about 4 ms dearer
    in this look than in Modern. A cached shape moved into place is one call."""
    key = (w, h, radius)
    shape = _SHAPES.get(key)
    if shape is None:
        shape = QPainterPath()
        rect = QRectF(0, 0, w, h)
        if radius * 2 >= min(w, h) - 1 and abs(w - h) < 1:
            shape.addEllipse(rect)            # a dot stays a dot
        else:
            tl, br = cuts(w, h, radius)
            if br:
                shape.addPolygon(cut_polygon(rect, tl, br))
                shape.closeSubpath()
            else:
                shape.addRect(rect)
        if len(_SHAPES) > 512:
            _SHAPES.clear()
        _SHAPES[key] = shape
    return shape


def _cut_path(path, rect, radius):
    path.addPath(_shape(rect.width(), rect.height(), radius).translated(rect.x(), rect.y()))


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


# ------------------------------------------------------------------ motion

GLYPHS = "#$%&*+<>/=0123456789ABCDEFXZ"
BUTTONS = ("PrimaryBtn", "GhostBtn", "PillBtn", "NavBtn", "DangerBtn", "Chip")


def ease(t):
    """Out-cubic: quick, then settling."""
    t = max(0.0, min(1.0, t))
    return 1 - (1 - t) ** 3


class _Clock(QObject):
    """The one timer every Cyber animation runs on, and only while one runs:
    an idle window wakes nothing. A widget asks for a run of `ms`; its paint
    reads progress() (0..1, None when it is not running) and the clock repaints
    it each frame, and once more at the end so it settles in its resting look."""

    def __init__(self):
        super().__init__()
        self._runs = {}
        self._timer = QTimer(self)
        self._timer.setInterval(16)
        self._timer.timeout.connect(self._tick)

    def start(self, w, ms):
        self._runs[w] = (time.monotonic(), ms / 1000.0)
        if not self._timer.isActive():
            self._timer.start()
        w.update()

    def progress(self, w):
        run = self._runs.get(w)
        if run is None:
            return None
        return min(1.0, (time.monotonic() - run[0]) / run[1])

    def running(self):
        return len(self._runs)

    def _tick(self):
        now = time.monotonic()
        for w, (t0, dur) in list(self._runs.items()):
            if now - t0 >= dur:
                del self._runs[w]
            try:
                w.update()
            except RuntimeError:            # the widget went while it ran
                self._runs.pop(w, None)
        if not self._runs:
            self._timer.stop()


CLOCK = None


def clock():
    global CLOCK
    if CLOCK is None:
        CLOCK = _Clock()
    return CLOCK


class _Sweep(QWidget):
    """A band of light across a button the pointer has just come onto --
    Orbit's button light sweep. A child over the button, deaf to the mouse."""

    def __init__(self, btn):
        super().__init__(btn)
        self.setObjectName("CyberSweep")
        self.setAttribute(Qt.WA_TransparentForMouseEvents, True)

    def run(self):
        self.setGeometry(self.parentWidget().rect())
        self.show()
        self.raise_()
        clock().start(self, 420)

    def paintEvent(self, _ev):
        pr = clock().progress(self)
        if pr is None:
            self.hide()
            return
        btn = self.parentWidget()
        # on a cyan face, white light; on a dark one, cyan
        bright = btn.objectName() == "PrimaryBtn" or (btn.isCheckable() and btn.isChecked())
        w, h = self.width(), self.height()
        band = max(18.0, h * 0.9)
        x = -band * 2 + (w + band * 3) * ease(pr)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setPen(Qt.NoPen)
        c = QColor(255, 255, 255, 90) if bright else QColor(CYAN)
        if not bright:
            c.setAlpha(46)
        p.setBrush(c)
        p.drawPolygon(QPolygonF([QPointF(x + band * 0.5, 0), QPointF(x + band * 1.2, 0),
                                 QPointF(x + band * 0.7, h), QPointF(x, h)]))
        edge = QColor(c)
        edge.setAlpha(min(255, c.alpha() * 2))
        p.setBrush(edge)
        p.drawPolygon(QPolygonF([QPointF(x + band * 1.3, 0), QPointF(x + band * 1.42, 0),
                                 QPointF(x + band * 0.92, h), QPointF(x + band * 0.8, h)]))
        p.end()


class _Boot(QWidget):
    """The window coming up: a scan line runs down it, the page appearing
    behind it, a few glitch bars riding on it, SYSTEM ONLINE typed in the middle.
    Once, at start-up, about two thirds of a second; deaf to the mouse."""

    MS = 680

    def __init__(self, host):
        super().__init__(host)
        self.setAttribute(Qt.WA_TransparentForMouseEvents, True)
        self.setGeometry(host.rect())
        self._rng = random.Random(7)
        self.show()
        self.raise_()
        clock().start(self, self.MS)

    def paintEvent(self, _ev):
        pr = clock().progress(self)
        if pr is None:
            self.hide()
            self.deleteLater()
            return
        w, h = self.width(), self.height()
        y = h * ease(min(1.0, pr * 1.08))
        p = QPainter(self)
        p.fillRect(QRectF(0, y, w, h - y), QColor(PAGE))
        glow = QLinearGradient(0, y - 46, 0, y)
        c0 = QColor(CYAN)
        c0.setAlpha(0)
        c1 = QColor(CYAN)
        c1.setAlpha(60)
        glow.setColorAt(0, c0)
        glow.setColorAt(1, c1)
        p.fillRect(QRectF(0, y - 46, w, 46), glow)
        p.fillRect(QRectF(0, y - 1, w, 2), QColor(CYAN))
        for _ in range(5):                   # glitch bars riding the line
            bw = self._rng.uniform(30, 220)
            bx = self._rng.uniform(0, max(1.0, w - bw))
            by = y + self._rng.uniform(-30, 14)
            col = QColor(YELLOW if self._rng.random() < 0.35 else CYAN)
            col.setAlpha(self._rng.randint(60, 160))
            p.fillRect(QRectF(bx, by, bw, self._rng.choice((1, 2, 3))), col)
        text = "VR GALLERY // SYSTEM ONLINE"
        f = mono(12)
        p.setFont(f)
        fm = p.fontMetrics()
        ty = h / 2.0
        if ty > y + 12:
            n = int(len(text) * min(1.0, pr / 0.5))
            tx = (w - fm.horizontalAdvance(text)) / 2.0
            tag(p, tx - TAG_PAD_L, ty - fm.height() / 2 - 2,
                text[:n] + ("_" if n < len(text) else ""), f)
        p.end()


def boot(host):
    """Run the start-up scan over `host` (the window's central widget)."""
    return _Boot(host)


def brackets(p, r, color=CYAN, arm=12.0, inset=5.0, width=2.0):
    """L-shaped brackets in two opposite corners of r -- top-right and
    bottom-left -- the HUD's 'locked on'."""
    r = QRectF(r)
    p.save()
    p.setRenderHint(QPainter.Antialiasing, False)
    pen = QPen(QColor(color), width)
    pen.setCapStyle(Qt.SquareCap)
    pen.setJoinStyle(Qt.MiterJoin)
    p.setPen(pen)
    p.setBrush(Qt.NoBrush)
    x1, y0 = r.right() - inset, r.top() + inset
    x0, y1 = r.left() + inset, r.bottom() - inset
    p.drawPolyline(QPolygonF([QPointF(x1 - arm, y0), QPointF(x1, y0), QPointF(x1, y0 + arm)]))
    p.drawPolyline(QPolygonF([QPointF(x0, y1 - arm), QPointF(x0, y1), QPointF(x0 + arm, y1)]))
    p.restore()


# ------------------------------------------------------------------ the backdrop

_BACK = {}


def backdrop(w, h, dpr=1.0):
    """The ground behind every page: near black, a faint grid with crosses at
    its major lines, a cold cyan haze at the top right and a red one low on the
    left -- a city at night behind the glass. Drawn once per size."""
    key = (w, h, round(dpr, 2))
    pm = _BACK.get(key)
    if pm is not None:
        return pm
    _BACK.clear()
    pm = QPixmap(max(1, int(w * dpr)), max(1, int(h * dpr)))
    pm.setDevicePixelRatio(dpr)
    pm.fill(QColor(PAGE))
    p = QPainter(pm)
    p.setRenderHint(QPainter.Antialiasing, True)
    for cx, cy, rad, col, a in ((w * 0.92, -h * 0.05, max(w, h) * 0.55, CYAN, 26),
                                (-w * 0.05, h * 1.02, max(w, h) * 0.5, RED, 20)):
        g = QRadialGradient(cx, cy, rad)
        c = QColor(col)
        c.setAlpha(a)
        g.setColorAt(0, c)
        c2 = QColor(col)
        c2.setAlpha(0)
        g.setColorAt(1, c2)
        p.fillRect(QRectF(0, 0, w, h), g)
    p.setRenderHint(QPainter.Antialiasing, False)
    step = 32
    p.setPen(QPen(QColor(255, 255, 255, 7), 1))
    for x in range(0, w, step):
        p.drawLine(x, 0, x, h)
    for y in range(0, h, step):
        p.drawLine(0, y, w, y)
    cross = QColor(CYAN)
    cross.setAlpha(34)
    p.setPen(QPen(cross, 1))
    for x in range(0, w, step * 4):
        for y in range(0, h, step * 4):
            p.drawLine(x - 3, y, x + 3, y)
            p.drawLine(x, y - 3, x, y + 3)
    p.end()
    _BACK[key] = pm
    return pm


class _Hud(QObject):
    """Paints what the stylesheet cannot -- the cut Card and Sidebar frames, the
    caption tags, the backdrop -- and starts the motion: tags type themselves
    in and page titles decode as a page comes up, buttons catch a sweep of
    light under the pointer. Their own stylesheet paints nothing there."""

    def eventFilter(self, obj, ev):
        t = ev.type()
        if t == QEvent.Paint:
            name = obj.objectName()
            if name in ("SectionLabel", "CardTitle") and isinstance(obj, QLabel):
                return self._paint_tag(obj)
            if name == "PageHeaderTitle" and isinstance(obj, QLabel):
                return self._paint_decode(obj)
            if name == "Card":
                p = QPainter(obj)
                card(p, obj.rect())
                p.end()
            elif name == "Sidebar":
                p = QPainter(obj)
                console(p, obj.rect())
                p.end()
            elif name == "Root":
                p = QPainter(obj)
                r = QRectF(ev.rect())
                d = obj.devicePixelRatioF()
                p.drawPixmap(r, backdrop(obj.width(), obj.height(), d),
                             QRectF(r.x() * d, r.y() * d, r.width() * d, r.height() * d))
                p.end()
            return False
        if t == QEvent.Show and isinstance(obj, QLabel):
            name = obj.objectName()
            if name in ("SectionLabel", "CardTitle"):
                clock().start(obj, 460)
            elif name == "PageHeaderTitle":
                clock().start(obj, 380)
        elif t == QEvent.Enter and obj.objectName() in BUTTONS and obj.isEnabled():
            sweep = obj.findChild(QWidget, "CyberSweep", Qt.FindDirectChildrenOnly)
            if sweep is None:
                sweep = _Sweep(obj)
            sweep.run()
        return False

    @staticmethod
    def _paint_tag(lab):
        """The whole tag, letters included. Coming up, its body wipes in from
        the left and then the letters type in behind a block cursor."""
        text = lab.text()
        if not text:
            return True
        pr = clock().progress(lab)
        wipe = 1.0 if pr is None else ease(pr / 0.45)
        typed = 1.0 if pr is None else max(0.0, min(1.0, (pr - 0.3) / 0.7))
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
        ww = max(TAG_SLANT + 1.0, w * wipe)
        p.drawPolygon(QPolygonF([QPointF(x, y), QPointF(x + ww, y),
                                 QPointF(x + ww - TAG_SLANT, y + h), QPointF(x, y + h)]))
        n = int(round(len(text) * typed))
        if n:
            p.setFont(lab.font())
            p.setPen(QColor(INK))
            p.drawText(QRectF(x + TAG_PAD_L, y, w, h), Qt.AlignLeft | Qt.AlignVCenter, text[:n])
        if pr is not None and typed < 1.0 and wipe >= 1.0:
            cx = x + TAG_PAD_L + fm.horizontalAdvance(text[:n]) + 1
            p.fillRect(QRectF(cx, y + 3, max(4.0, fm.averageCharWidth() * 0.8), h - 6), QColor(INK))
        p.end()
        return True

    @staticmethod
    def _paint_decode(lab):
        """A title coming up: each letter flickers through glyphs and settles,
        left to right -- Orbit's tab decode. At rest the label paints itself."""
        pr = clock().progress(lab)
        if pr is None:
            return False
        text = lab.text()
        rng = random.Random(int(pr * 40))   # a new scramble each frame or two
        out = []
        for i, ch in enumerate(text):
            settle = 0.2 + 0.8 * (i + 1) / max(1, len(text))
            out.append(ch if ch == " " or pr >= settle else rng.choice(GLYPHS))
        p = QPainter(lab)
        p.setFont(lab.font())
        p.setPen(QColor(WHITE))
        p.drawText(QRectF(lab.contentsRect()), int(lab.alignment().value), "".join(out))
        p.end()
        return True


_HUD = None


def apply(app):
    """Fonts, the cut corners and the HUD painter, before anything is built."""
    global _HUD
    resolve_fonts()
    f = QFont(TEXT)
    f.setPixelSize(14)
    app.setFont(f)
    _cut_everything()
    clock()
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
#Root {{ background: transparent; }}
QMainWindow {{ background: {PAGE}; }}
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
