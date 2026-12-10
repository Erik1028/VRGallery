import UIKit

/// Thumbnails and viewer pictures from the PC: fetched once, decoded off the main
/// thread and prepared for display there too, kept in memory (and in URLCache on
/// disk, so the next start is quick). Two cells asking for the same picture share
/// one download.
@MainActor
final class ImagePipeline {
    static let shared = ImagePipeline()

    private let memory: NSCache<NSURL, UIImage> = {
        let c = NSCache<NSURL, UIImage>()
        c.totalCostLimit = 160 << 20
        return c
    }()
    private var running: [URL: Task<UIImage?, Never>] = [:]

    func cached(_ url: URL) -> UIImage? { memory.object(forKey: url as NSURL) }

    func image(_ url: URL, api: API) async -> UIImage? {
        if let hit = memory.object(forKey: url as NSURL) { return hit }
        if let task = running[url] { return await task.value }
        let task = Task<UIImage?, Never> {
            guard let data = try? await api.data(url) else { return nil }
            return await Task.detached(priority: .userInitiated) { () -> UIImage? in
                guard let img = UIImage(data: data) else { return nil }
                return img.preparingForDisplay() ?? img      // decoded now, not on the first scroll frame
            }.value
        }
        running[url] = task
        let img = await task.value
        running[url] = nil
        if let img {
            let cost = Int(img.size.width * img.size.height * img.scale * img.scale * 4)
            memory.setObject(img, forKey: url as NSURL, cost: cost)
        }
        return img
    }

    func forget(_ url: URL) { memory.removeObject(forKey: url as NSURL) }
}
