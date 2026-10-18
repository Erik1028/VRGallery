"""A thumbnail is asked for once, and the lightbox's stand-in keeps the view."""
import pytest

pytest.importorskip("PySide6")
from PySide6.QtCore import QPointF
from PySide6.QtGui import QImage, QPixmap
from PySide6.QtWidgets import QApplication


@pytest.fixture(scope="module")
def app():
    return QApplication.instance() or QApplication([])


class _Signal:
    def __init__(self):
        self.slot = None

    def connect(self, f):
        self.slot = f


class _Bridge:
    def __init__(self):
        self.thumb_ready = _Signal()


class _Item:
    def __init__(self, pid):
        self.id, self.path, self.mtime, self.filesize = pid, f"p{pid}.png", 1.0, 10


def test_a_tile_repainted_before_its_thumbnail_lands_does_not_ask_again(app):
    """The worker lets go of the photo when it posts the image; the grid
    repaints before the post is handled. That asked twice for nearly every
    thumbnail of a fast scroll."""
    from vrgallery.gridmodel import ThumbCache

    class Svc:
        calls = []

        def request_thumb(self, pid, *a):
            self.calls.append(pid)
            return True

    bridge = _Bridge()
    cache = ThumbCache(Svc(), bridge)
    it = _Item(5)
    for _ in range(4):                       # four paints while it is on its way
        assert cache.get(it) is None
    assert Svc.calls == [5]
    img = QImage(8, 8, QImage.Format_RGB32)
    img.fill(0)
    bridge.thumb_ready.slot(5, img)
    assert cache.get(it) is not None and Svc.calls == [5]


def test_a_request_the_service_did_not_queue_is_asked_again(app):
    """A sweep job already holding the photo delivers no image, so nothing may
    wait for one."""
    from vrgallery.gridmodel import ThumbCache

    class Svc:
        calls = []

        def request_thumb(self, pid, *a):
            self.calls.append(pid)
            return False

    cache = ThumbCache(Svc(), _Bridge())
    cache.get(_Item(9))
    cache.get(_Item(9))
    assert Svc.calls == [9, 9]


def test_the_full_image_replaces_the_stand_in_without_moving_the_view(app):
    from vrgallery.lightbox import ImageView

    v = ImageView()
    v.resize(800, 450)
    thumb = QPixmap(512, 288)
    v.set_pixmap(thumb)
    v._zoom, v._center = 3.0, QPointF(0.3, 0.6)
    v.set_pixmap(QPixmap(3840, 2160), keep_view=True)
    assert v._zoom == 3.0 and v._center == QPointF(0.3, 0.6)
    v.set_pixmap(QPixmap(3840, 2160))         # another photo: fitted again
    assert v._zoom == 1.0 and v._center == QPointF(0.5, 0.5)
