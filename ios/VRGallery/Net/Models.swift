import Foundation

// The shapes VR Gallery's phone server (vrgallery/phoneweb.py on the PC) answers with.
// Field names follow its JSON exactly; anything the server may leave out is optional.

struct ServerInfo: Decodable {
    let photos: Int
    let favorites: Int
    let name: String
    let edit: Bool?
}

/// One photo (or recording) in a list.
struct PhotoItem: Decodable, Identifiable, Hashable {
    let id: Int
    let t: String          // taken at, ISO
    let d: String          // day, YYYY-MM-DD
    let w: String          // world name
    var f: Bool            // favorite
    let v: Bool            // a recording
    let r: Double          // width / height, 0 when unknown

    var aspect: CGFloat { r > 0 ? CGFloat(r) : 16.0 / 9.0 }
}

struct PhotoPage: Decodable {
    let items: [PhotoItem]
    let total: Int
}

struct World: Decodable, Identifiable, Hashable {
    let id: String
    let name: String
    let n: Int
    let cover: Int?
    let last: String?
}

struct Person: Decodable, Identifiable, Hashable {
    var id: String { name }
    let name: String
    let n: Int
    let cover: Int?
    let last: String?
}

struct Album: Decodable, Identifiable, Hashable {
    let id: Int
    let name: String
    let n: Int
    let cover: Int?
}

struct Month: Decodable, Identifiable, Hashable {
    var id: String { k }
    let k: String          // YYYY-MM
    let n: Int
    let cover: Int?
}

struct HomeData: Decodable {
    struct Latest: Decodable { let id: Int; let t: String; let w: String; let world: String }
    struct Memory: Decodable, Identifiable, Hashable {
        var id: String { day }
        let day: String
        let years: Int
        let n: Int
        let cover: Int?
    }
    let photos: Int
    let bytes: Int64
    let favorites: Int
    let days: Int
    let worlds: Int
    let latest: Latest?
    let recent: [World]
    let on_this_day: [Memory]
    let people: [Person]
    let random_day: String
}

struct PhotoDetail: Decodable {
    let id: Int
    let t: String
    let w: String
    let f: Bool
    let rating: Int
    let people: [String]
    let file: String
    let size: Int64
    let wh: [Int]
    let v: Bool
    let world_id: String?
    let instance: String?
    let avatar: String?
    let albums: [Int]?
}

struct ActResult: Decodable {
    let ok: Bool
    let error: String?
    let removed: [Int]?
    let album: Int?
    let name: String?
}

/// What a list of photos shows: everything, favorites, or one world, person, album, month, day, search.
enum PhotoQuery: Hashable {
    case all, favorites
    case world(String, String)        // id, name
    case person(String)
    case album(Int, String)
    case month(String)                // YYYY-MM
    case day(String)                  // YYYY-MM-DD
    case search(String)

    var params: [URLQueryItem] {
        switch self {
        case .all: return [URLQueryItem(name: "f", value: "all")]
        case .favorites: return [URLQueryItem(name: "f", value: "fav")]
        case .world(let id, _): return [URLQueryItem(name: "world", value: id)]
        case .person(let name): return [URLQueryItem(name: "person", value: name)]
        case .album(let id, _): return [URLQueryItem(name: "album", value: String(id))]
        case .month(let k): return [URLQueryItem(name: "month", value: k)]
        case .day(let d): return [URLQueryItem(name: "day", value: d)]
        case .search(let q): return [URLQueryItem(name: "q", value: q)]
        }
    }

    var title: String {
        switch self {
        case .all: return "Photos"
        case .favorites: return "Favorites"
        case .world(_, let name): return name
        case .person(let name): return name
        case .album(_, let name): return name
        case .month(let k): return Words.month(k)
        case .day(let d): return Words.day(d)
        case .search(let q): return "“\(q)”"
        }
    }
}
