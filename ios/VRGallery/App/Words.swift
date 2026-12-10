import Foundation

/// Dates and counts the way the desktop app says them.
enum Words {
    private static let posix = Locale(identifier: "en_US_POSIX")

    private static func date(_ day: String) -> Date? {
        let f = DateFormatter()
        f.locale = posix
        f.dateFormat = "yyyy-MM-dd"
        return f.date(from: String(day.prefix(10)))
    }

    private static func fmt(_ d: Date, _ pattern: String) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US")
        f.dateFormat = pattern
        return f.string(from: d)
    }

    /// "Today", "Yesterday", "Monday, November 4", "Thursday, November 7, 2024".
    static func day(_ day: String) -> String {
        guard let d = date(day) else { return day.isEmpty ? "Undated" : day }
        let cal = Calendar.current
        if cal.isDateInToday(d) { return "Today" }
        if cal.isDateInYesterday(d) { return "Yesterday" }
        let sameYear = cal.component(.year, from: d) == cal.component(.year, from: Date())
        return fmt(d, sameYear ? "EEEE, MMMM d" : "EEEE, MMMM d, yyyy")
    }

    static func shortDay(_ day: String) -> String {
        guard let d = date(day) else { return day }
        return fmt(d, "MMM d, yyyy")
    }

    /// "2026-11" -> "November 2026"
    static func month(_ k: String) -> String {
        guard let d = date(k + "-01") else { return k }
        return fmt(d, "MMMM yyyy")
    }

    static func monthName(_ k: String) -> String {
        guard let d = date(k + "-01") else { return k }
        return fmt(d, "MMMM")
    }

    static func time(_ iso: String) -> String {
        iso.count >= 16 ? String(iso.dropFirst(11).prefix(5)) : ""
    }

    static func when(_ iso: String) -> String {
        let t = time(iso)
        return day(String(iso.prefix(10))) + (t.isEmpty ? "" : " · " + t)
    }

    static func ago(_ iso: String?) -> String {
        guard let iso, let d = date(iso) else { return "" }
        let days = Calendar.current.dateComponents([.day], from: Calendar.current.startOfDay(for: d),
                                                    to: Calendar.current.startOfDay(for: Date())).day ?? 0
        if days <= 0 { return "today" }
        if days == 1 { return "yesterday" }
        if days < 30 { return "\(days) days ago" }
        if days < 365 { let m = max(1, Int((Double(days) / 30).rounded())); return m == 1 ? "a month ago" : "\(m) months ago" }
        let y = Int((Double(days) / 365).rounded())
        return y <= 1 ? "a year ago" : "\(y) years ago"
    }

    static func count(_ n: Int, _ word: String) -> String {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.locale = Locale(identifier: "en_US")
        return (f.string(from: NSNumber(value: n)) ?? "\(n)") + " " + word + (n == 1 ? "" : "s")
    }

    static func number(_ n: Int) -> String {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.locale = Locale(identifier: "en_US")
        return f.string(from: NSNumber(value: n)) ?? "\(n)"
    }

    static func bytes(_ b: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: b, countStyle: .file)
    }
}
