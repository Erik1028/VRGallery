import SwiftUI
import UIKit

/// UIKit's scroll view does pinch-zoom the way every iPhone photo app does -- momentum, bounce,
/// zooming about the fingers -- which SwiftUI gestures only approximate. Double-tap zooms to the
/// tapped point and back; a single tap (once a double is ruled out) is passed up.
struct ZoomableImage: UIViewRepresentable {
    let image: UIImage?
    let onTap: () -> Void
    let onZoom: (CGFloat) -> Void

    func makeUIView(context: Context) -> ZoomScrollView {
        let v = ZoomScrollView()
        v.onTap = onTap
        v.onZoom = onZoom
        v.setImage(image)
        return v
    }

    func updateUIView(_ v: ZoomScrollView, context: Context) {
        v.onTap = onTap
        v.onZoom = onZoom
        if v.imageView.image !== image { v.setImage(image) }
    }
}

final class ZoomScrollView: UIScrollView, UIScrollViewDelegate {
    let imageView = UIImageView()
    var onTap: (() -> Void)?
    var onZoom: ((CGFloat) -> Void)?
    private var fittedFor: CGSize = .zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        delegate = self
        minimumZoomScale = 1
        maximumZoomScale = 6
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        contentInsetAdjustmentBehavior = .never
        decelerationRate = .fast
        backgroundColor = .clear
        imageView.contentMode = .scaleAspectFit
        imageView.clipsToBounds = true
        addSubview(imageView)

        let double = UITapGestureRecognizer(target: self, action: #selector(doubleTapped(_:)))
        double.numberOfTapsRequired = 2
        addGestureRecognizer(double)
        let single = UITapGestureRecognizer(target: self, action: #selector(singleTapped))
        single.require(toFail: double)
        addGestureRecognizer(single)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// A sharper picture of the same photo keeps the zoom and the place you were looking at.
    func setImage(_ img: UIImage?) {
        let sameShape = imageView.image.map { old in
            guard let img else { return false }
            return abs(old.size.width / max(1, old.size.height) - img.size.width / max(1, img.size.height)) < 0.01
        } ?? false
        imageView.image = img
        if !sameShape {
            zoomScale = 1
            fittedFor = .zero
        }
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0 else { return }
        if fittedFor != bounds.size, zoomScale <= 1.001 {
            fittedFor = bounds.size
            let fit = fittedSize()
            imageView.frame = CGRect(origin: .zero, size: fit)
            contentSize = fit
        }
        center()
    }

    private func fittedSize() -> CGSize {
        guard let img = imageView.image, img.size.width > 0, img.size.height > 0 else { return bounds.size }
        let s = min(bounds.width / img.size.width, bounds.height / img.size.height)
        return CGSize(width: img.size.width * s, height: img.size.height * s)
    }

    private func center() {
        let w = imageView.frame.width, h = imageView.frame.height
        contentInset = UIEdgeInsets(top: max(0, (bounds.height - h) / 2), left: max(0, (bounds.width - w) / 2),
                                    bottom: 0, right: 0)
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { imageView }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        center()
        onZoom?(zoomScale)
    }

    @objc private func singleTapped() { onTap?() }

    @objc private func doubleTapped(_ g: UITapGestureRecognizer) {
        if zoomScale > 1.01 {
            setZoomScale(1, animated: true)
        } else {
            let p = g.location(in: imageView)
            let scale: CGFloat = 2.6
            let size = CGSize(width: bounds.width / scale, height: bounds.height / scale)
            zoom(to: CGRect(x: p.x - size.width / 2, y: p.y - size.height / 2, width: size.width, height: size.height),
                 animated: true)
        }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }
}
