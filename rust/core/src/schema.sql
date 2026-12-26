-- The library, as the Python app made it: the two can use the same one.

CREATE TABLE IF NOT EXISTS photos(
  id INTEGER PRIMARY KEY,
  path TEXT UNIQUE NOT NULL,
  folder TEXT,
  filename TEXT,
  taken_at TEXT,
  day TEXT,
  width INTEGER DEFAULT 0,
  height INTEGER DEFAULT 0,
  filesize INTEGER DEFAULT 0,
  mtime REAL DEFAULT 0,
  world_id TEXT,
  world_name TEXT,
  meta_source TEXT DEFAULT 'none',
  favorite INTEGER DEFAULT 0,
  luma REAL,
  dhash TEXT,
  scanned INTEGER DEFAULT 0,
  missing INTEGER DEFAULT 0,
  avatar_name TEXT,
  session_id INTEGER,
  instance_type TEXT,
  region TEXT,
  rating INTEGER DEFAULT 0,
  is_video INTEGER DEFAULT 0,
  deleted_at TEXT,
  author_name TEXT,
  author_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_photos_taken ON photos(taken_at);
CREATE INDEX IF NOT EXISTS idx_photos_day ON photos(day);
CREATE INDEX IF NOT EXISTS idx_photos_world ON photos(world_id);
CREATE INDEX IF NOT EXISTS idx_photos_avatar ON photos(avatar_name);
CREATE INDEX IF NOT EXISTS idx_photos_session ON photos(session_id);

CREATE TABLE IF NOT EXISTS photo_players(
  photo_id INTEGER NOT NULL,
  name TEXT NOT NULL,
  user_id TEXT,
  PRIMARY KEY(photo_id, name)
);
CREATE INDEX IF NOT EXISTS idx_pp_name ON photo_players(name);

-- where in the frame somebody is: x/y is the top-left of the box and w/h its size, all as fractions of the
-- image, so a tag keeps its place at any zoom, window size or re-encode
CREATE TABLE IF NOT EXISTS photo_tags(
  id INTEGER PRIMARY KEY,
  photo_id INTEGER NOT NULL,
  name TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  w REAL DEFAULT 0,
  h REAL DEFAULT 0,
  created_at TEXT,
  -- the colour fingerprint of the box, so the next one like it can be named
  -- without asking. See sig.rs. Zero length means "tried and could not".
  sig BLOB
);
CREATE INDEX IF NOT EXISTS idx_tags_photo ON photo_tags(photo_id);
CREATE INDEX IF NOT EXISTS idx_tags_name ON photo_tags(name);
CREATE UNIQUE INDEX IF NOT EXISTS idx_tags_uniq ON photo_tags(photo_id, name);

CREATE TABLE IF NOT EXISTS albums(
  id INTEGER PRIMARY KEY,
  name TEXT UNIQUE NOT NULL,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS album_photos(
  album_id INTEGER NOT NULL,
  photo_id INTEGER NOT NULL,
  added_at TEXT,
  PRIMARY KEY(album_id, photo_id)
);

CREATE TABLE IF NOT EXISTS sessions(
  id INTEGER PRIMARY KEY,
  log_file TEXT,
  world_id TEXT,
  world_name TEXT,
  start_at TEXT,
  end_at TEXT,
  instance_type TEXT,
  region TEXT
);
CREATE INDEX IF NOT EXISTS idx_sessions_start ON sessions(start_at);
CREATE TABLE IF NOT EXISTS session_players(
  session_id INTEGER NOT NULL,
  name TEXT NOT NULL,
  user_id TEXT,
  join_at TEXT,
  leave_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_sp_session ON session_players(session_id);

CREATE TABLE IF NOT EXISTS avatar_events(
  id INTEGER PRIMARY KEY,
  log_file TEXT,
  at TEXT NOT NULL,
  player TEXT NOT NULL,
  avatar TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_av_at ON avatar_events(at);
CREATE UNIQUE INDEX IF NOT EXISTS idx_av_uniq ON avatar_events(at, player, avatar);

CREATE TABLE IF NOT EXISTS logs(
  file TEXT PRIMARY KEY,
  size INTEGER,
  mtime REAL
);
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT);
