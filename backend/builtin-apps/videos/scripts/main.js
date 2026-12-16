import { fs, sqlite, fileRef, uploadRef } from 'bf';

const VIDEO_KEY = 'videos';
const DATA_KEY = 'data';
const DB_PATH = 'videos.db';
const THUMB_DIR = 'thumbs';
const VIDEO_EXTS = [
  'mp4', 'mkv', 'webm', 'mov', 'm4v', 'avi', 'ts', 'm2ts', 'flv',
  'wmv', 'rmvb', 'rm', 'mpg', 'mpeg', 'ogv', '3gp', 'asf', 'divx', 'vob'
];

const VIDEO_MIME = {
  mp4: 'video/mp4',
  m4v: 'video/mp4',
  webm: 'video/webm',
  mkv: 'video/x-matroska',
  mov: 'video/quicktime',
  avi: 'video/x-msvideo',
  ts: 'video/mp2t',
  m2ts: 'video/mp2t',
  flv: 'video/x-flv',
  wmv: 'video/x-ms-wmv',
  mpg: 'video/mpeg',
  mpeg: 'video/mpeg',
  ogv: 'video/ogg',
  '3gp': 'video/3gpp',
  asf: 'video/x-ms-asf',
  vob: 'video/dvd'
};

const dbPromise = { current: null };

function bad(message, code) {
  const error = new Error(message);
  error.code = code || 'BAD_REQUEST';
  throw error;
}

function asNumber(value, fallback) {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : fallback;
}

function extOf(name) {
  const text = String(name || '');
  const index = text.lastIndexOf('.');
  return index > 0 ? text.slice(index + 1).toLowerCase() : '';
}

function isVideo(name) {
  return VIDEO_EXTS.indexOf(extOf(name)) >= 0;
}

function normalize(input) {
  const rel = String(input == null ? '' : input).replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
  if (rel.includes('..') || rel.startsWith('/')) bad('路径非法', 'PATH_INVALID');
  return rel;
}

function parentOf(rel) {
  if (!rel) return '';
  const index = rel.lastIndexOf('/');
  return index < 0 ? '' : rel.slice(0, index);
}

function joinPath(parent, name) {
  return parent ? parent + '/' + name : name;
}

function fnv1a(text) {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, '0');
}

function thumbRel(path) {
  return THUMB_DIR + '/' + fnv1a(path) + '.jpg';
}

function fileExists(key, path) {
  try {
    const stat = fs.stat(key, path);
    return !!stat && stat.type === 'file';
  } catch (error) {
    return false;
  }
}

function nowText() {
  const date = new Date();
  const pad = (value) => String(value).padStart(2, '0');
  return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate()) + ' ' +
    pad(date.getHours()) + ':' + pad(date.getMinutes()) + ':' + pad(date.getSeconds());
}

function textAgo(hours) {
  const date = new Date(Date.now() - hours * 3600 * 1000);
  const pad = (value) => String(value).padStart(2, '0');
  return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate()) + ' ' +
    pad(date.getHours()) + ':' + pad(date.getMinutes()) + ':' + pad(date.getSeconds());
}

function textMs(value) {
  const match = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}):(\d{2})$/.exec(String(value || ''));
  if (!match) return 0;
  return new Date(
    Number(match[1]), Number(match[2]) - 1, Number(match[3]),
    Number(match[4]), Number(match[5]), Number(match[6])
  ).getTime();
}

function finishedTail(duration) {
  const tail = duration * 0.02;
  return Math.min(15, tail);
}

function stateOf(position, duration) {
  if (duration > 0 && position >= duration - finishedTail(duration)) return 'finished';
  return position > 0 ? 'watching' : 'none';
}

async function openDb() {
  if (dbPromise.current) return dbPromise.current;
  dbPromise.current = sqlite.open(DATA_KEY, DB_PATH);
  const db = await dbPromise.current;
  await db.exec(
    'CREATE TABLE IF NOT EXISTS progress (' +
      'path TEXT PRIMARY KEY, ' +
      'position REAL NOT NULL DEFAULT 0, ' +
      'duration REAL NOT NULL DEFAULT 0, ' +
      'updated_at TEXT NOT NULL DEFAULT \'\')'
  );
  await db.exec(
    'CREATE TABLE IF NOT EXISTS diag (' +
      'id INTEGER PRIMARY KEY AUTOINCREMENT, ' +
      'ts TEXT NOT NULL DEFAULT \'\', ' +
      'kind TEXT NOT NULL DEFAULT \'\', ' +
      'detail TEXT NOT NULL DEFAULT \'\')'
  );
  await db.exec(
    'CREATE TABLE IF NOT EXISTS thumb_fail (' +
      'path TEXT PRIMARY KEY, ' +
      'reason TEXT NOT NULL DEFAULT \'\', ' +
      'detail TEXT NOT NULL DEFAULT \'\', ' +
      'size INTEGER NOT NULL DEFAULT 0, ' +
      'mtime TEXT NOT NULL DEFAULT \'\', ' +
      'updated_at TEXT NOT NULL DEFAULT \'\')'
  );
  await db.exec(
    'CREATE TABLE IF NOT EXISTS thumb_file (' +
      'path TEXT PRIMARY KEY, ' +
      'file TEXT NOT NULL DEFAULT \'\', ' +
      'updated_at TEXT NOT NULL DEFAULT \'\')'
  );
  return db;
}

async function progressMap() {
  const db = await openDb();
  const rows = (await db.query('SELECT path, position, duration FROM progress')).rows || [];
  const map = {};
  for (const row of rows) map[String(row.path)] = row;
  return map;
}

async function failMap() {
  const db = await openDb();
  const rows = (await db.query('SELECT path, reason, size, mtime, updated_at FROM thumb_fail')).rows || [];
  const map = {};
  for (const row of rows) map[String(row.path)] = row;
  return map;
}

function failApplies(row, size, mtime) {
  if (!row) return false;
  if (asNumber(row.size, -1) !== size) return false;
  if (String(row.mtime || '') !== mtime) return false;
  if (String(row.reason || '') === 'native-slow' && String(row.updated_at || '') < textAgo(24)) return false;
  return true;
}

export async function listDir(payload) {
  const rel = normalize((payload || {}).path);
  let items = [];
  try {
    items = fs.list(VIDEO_KEY, rel);
  } catch (error) {
    bad('目录不存在', 'PATH_NOT_FOUND');
  }
  const progress = await progressMap();
  const fails = await failMap();
  const entries = [];
  const missing = [];
  for (const item of items) {
    if (!item || !item.name) continue;
    const name = String(item.name);
    if (name.startsWith('.')) continue;
    const isDir = item.type === 'dir';
    if (!isDir && !isVideo(name)) continue;
    const childPath = joinPath(rel, name);
    const row = progress[childPath];
    const position = row ? asNumber(row.position, 0) : 0;
    const duration = row ? asNumber(row.duration, 0) : 0;
    const size = asNumber(item.size, 0);
    const mtime = item.mtime ? String(item.mtime) : '';
    const hasThumb = isDir ? false : fileExists(DATA_KEY, thumbRel(childPath));
    if (hasThumb) missing.push(childPath);
    const fail = isDir ? null : fails[childPath];
    const thumbFailed = hasThumb ? false : failApplies(fail, size, mtime);
    entries.push({
      name,
      path: childPath,
      isDir,
      size,
      mtime,
      ext: isDir ? '' : extOf(name).toUpperCase(),
      position,
      duration,
      state: isDir ? 'none' : stateOf(position, duration),
      hasThumb,
      thumbFailed,
      thumbFailReason: thumbFailed ? String(fail.reason || '') : ''
    });
  }
  if (missing.length) await rememberThumbs(missing);
  return { ok: true, path: rel, parent: parentOf(rel), entries };
}

async function rememberThumbs(paths) {
  const db = await openDb();
  const rows = (await db.query('SELECT path FROM thumb_file')).rows || [];
  const known = {};
  for (const row of rows) known[String(row.path)] = true;
  for (const path of paths) {
    if (known[path]) continue;
    await db.exec(
      'INSERT OR REPLACE INTO thumb_file (path, file, updated_at) VALUES (?, ?, ?)',
      [path, thumbRel(path), nowText()]
    );
  }
}

export async function progressGet(payload) {
  const rel = normalize((payload || {}).path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  const db = await openDb();
  const rows = (await db.query('SELECT position, duration FROM progress WHERE path = ?', [rel])).rows || [];
  const row = rows[0];
  const position = row ? asNumber(row.position, 0) : 0;
  const duration = row ? asNumber(row.duration, 0) : 0;
  return { ok: true, path: rel, position, duration, state: stateOf(position, duration) };
}

export async function progressSave(payload) {
  const input = payload || {};
  const rel = normalize(input.path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  const position = Math.max(0, asNumber(input.position, 0));
  const duration = Math.max(0, asNumber(input.duration, 0));
  const db = await openDb();
  await db.exec(
    'INSERT INTO progress (path, position, duration, updated_at) VALUES (?, ?, ?, ?) ' +
      'ON CONFLICT(path) DO UPDATE SET position = excluded.position, duration = excluded.duration, updated_at = excluded.updated_at',
    [rel, position, duration, nowText()]
  );
  return { ok: true, path: rel, position, duration, state: stateOf(position, duration) };
}

export async function progressClear(payload) {
  const rel = normalize((payload || {}).path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  const db = await openDb();
  await db.exec('DELETE FROM progress WHERE path = ?', [rel]);
  return { ok: true, path: rel, position: 0, duration: 0, state: 'none' };
}

export async function report(payload) {
  const input = payload || {};
  const kind = String(input.kind || 'unknown').slice(0, 40);
  const detail = String(input.detail || '').slice(0, 4000);
  const db = await openDb();
  await db.exec('INSERT INTO diag (ts, kind, detail) VALUES (?, ?, ?)', [nowText(), kind, detail]);
  await db.exec('DELETE FROM diag WHERE id NOT IN (SELECT id FROM diag ORDER BY id DESC LIMIT 200)');
  return { ok: true };
}

export async function thumbFail(payload) {
  const input = payload || {};
  const rel = normalize(input.path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  const reason = String(input.reason || 'unknown').slice(0, 40);
  const detail = String(input.detail || '').slice(0, 4000);
  let size = 0;
  let mtime = '';
  try {
    const stat = fs.stat(VIDEO_KEY, rel);
    size = asNumber(stat && stat.size, 0);
    mtime = stat && stat.mtime ? String(stat.mtime) : '';
  } catch (error) {}
  const db = await openDb();
  await db.exec(
    'INSERT INTO thumb_fail (path, reason, detail, size, mtime, updated_at) VALUES (?, ?, ?, ?, ?, ?) ' +
      'ON CONFLICT(path) DO UPDATE SET reason = excluded.reason, detail = excluded.detail, ' +
      'size = excluded.size, mtime = excluded.mtime, updated_at = excluded.updated_at',
    [rel, reason, detail, size, mtime, nowText()]
  );
  return { ok: true, path: rel, reason };
}

export async function cleanupThumbs() {
  const db = await openDb();
  const stale = textAgo(24);

  let removedProgress = 0;
  const progressRows = (await db.query('SELECT path FROM progress')).rows || [];
  for (const row of progressRows) {
    const rel = String(row.path || '');
    if (rel && fileExists(VIDEO_KEY, rel)) continue;
    await db.exec('DELETE FROM progress WHERE path = ?', [rel]);
    removedProgress += 1;
  }

  let removedFails = 0;
  const failRows = (await db.query('SELECT path, reason, size, mtime, updated_at FROM thumb_fail')).rows || [];
  for (const row of failRows) {
    const rel = String(row.path || '');
    let stat = null;
    try {
      stat = fs.stat(VIDEO_KEY, rel);
    } catch (error) {}
    const gone = !stat || stat.type !== 'file';
    const changed = !gone && (asNumber(row.size, -1) !== asNumber(stat.size, 0) ||
      String(row.mtime || '') !== (stat.mtime ? String(stat.mtime) : ''));
    const expired = String(row.reason || '') === 'native-slow' && String(row.updated_at || '') < stale;
    if (!gone && !changed && !expired) continue;
    await db.exec('DELETE FROM thumb_fail WHERE path = ?', [rel]);
    removedFails += 1;
  }

  const owners = {};
  const fileRows = (await db.query('SELECT path, file FROM thumb_file')).rows || [];
  for (const row of fileRows) owners[String(row.file || '')] = String(row.path || '');

  let removedThumbs = 0;
  let removedMaps = 0;
  const dropped = {};
  let files = [];
  try {
    files = fs.list(DATA_KEY, THUMB_DIR) || [];
  } catch (error) {
    files = [];
  }
  for (const item of files) {
    if (!item || !item.name || item.type === 'dir') continue;
    const name = String(item.name);
    if (!/\.jpg$/i.test(name)) continue;
    const target = THUMB_DIR + '/' + name;
    const owner = owners[target] || '';
    const orphan = !owner;
    const gone = owner ? !fileExists(VIDEO_KEY, owner) : false;
    if (!orphan && !gone) continue;
    if (orphan) {
      const age = textMs(item.mtime);
      if (!age || Date.now() - age < 7 * 24 * 3600 * 1000) continue;
    }
    try {
      fs(DATA_KEY).purge(target);
      removedThumbs += 1;
    } catch (error) {
      continue;
    }
    if (owner) {
      await db.exec('DELETE FROM thumb_file WHERE path = ?', [owner]);
      dropped[owner] = true;
      removedMaps += 1;
    }
  }

  for (const row of fileRows) {
    const rel = String(row.path || '');
    if (dropped[rel]) continue;
    if (fileExists(VIDEO_KEY, rel)) continue;
    await db.exec('DELETE FROM thumb_file WHERE path = ?', [rel]);
    removedMaps += 1;
  }

  return { ok: true, removedProgress, removedFails, removedThumbs, removedMaps };
}

export function media(payload) {
  const rel = normalize((payload || {}).path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  if (!isVideo(rel)) bad('不是视频文件', 'PATH_INVALID');
  if (!fileExists(VIDEO_KEY, rel)) bad('文件不存在', 'PATH_NOT_FOUND');
  return fileRef(VIDEO_KEY, rel, {
    name: rel.split('/').pop(),
    mime: VIDEO_MIME[extOf(rel)] || 'application/octet-stream'
  });
}

export function thumbnail(payload) {
  const rel = normalize((payload || {}).path);
  if (!rel) bad('缺少路径', 'PATH_INVALID');
  const target = thumbRel(rel);
  if (!fileExists(DATA_KEY, target)) bad('缩略图不存在', 'THUMB_NOT_FOUND');
  return fileRef(DATA_KEY, target, { name: 'thumb.jpg', mime: 'image/jpeg' });
}

export async function thumbTarget(payload) {
  const rel = normalize((payload || {}).path);
  if (!rel || !isVideo(rel)) bad('不是视频文件', 'PATH_INVALID');
  fs(DATA_KEY).mkdir(THUMB_DIR);
  const target = thumbRel(rel);
  const db = await openDb();
  await db.exec(
    'INSERT OR REPLACE INTO thumb_file (path, file, updated_at) VALUES (?, ?, ?)',
    [rel, target, nowText()]
  );
  await db.exec('DELETE FROM thumb_fail WHERE path = ?', [rel]);
  return uploadRef(DATA_KEY, target, { name: 'thumb.jpg' });
}