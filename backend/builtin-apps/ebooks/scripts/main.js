import { fs, sqlite, log, fileRef, uploadRef, hash, background, push } from 'bf';

const META_KEY = 'library';
const BOOKS_KEY = 'books';
const DB_PATH = '.brookfile/metadata.db';
const BOOK_EXT = ['.epub', '.pdf', '.txt'];
const MAX_SCAN = 1200;

function bad(message, code) {
  const err = new Error(message);
  err.code = code || 'APP_METHOD_FAILED';
  throw err;
}

function safeRel(value) {
  const rel = String(value || '').replace(/\\/g, '/').replace(/\0/g, '').trim();
  if (!rel || rel.startsWith('/') || rel.includes('..')) bad('路径非法', 'PATH_INVALID');
  return rel;
}

function base(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? path : path.slice(index + 1);
}

function dirOf(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? '' : path.slice(0, index);
}

function titleOf(name) {
  return String(name || '').replace(/\.(epub|pdf|txt)$/i, '').replace(/_/g, ' ');
}

function formatOf(name) {
  const lower = String(name || '').toLowerCase();
  if (lower.endsWith('.epub')) return 'epub';
  if (lower.endsWith('.pdf')) return 'pdf';
  if (lower.endsWith('.txt')) return 'txt';
  return '';
}

function mimeOf(name) {
  const format = formatOf(name);
  if (format === 'pdf') return 'application/pdf';
  if (format === 'epub') return 'application/epub+zip';
  if (format === 'txt') return 'text/plain; charset=utf-8';
  return 'application/octet-stream';
}

function nowSql() {
  return new Date().toISOString().replace('T', ' ').slice(0, 19);
}

function asNumber(value, fallback) {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : fallback;
}

async function openDb() {
  const db = await sqlite.open(META_KEY, DB_PATH);
  await db.exec("CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT)");
  await db.exec("CREATE TABLE IF NOT EXISTS books (id TEXT PRIMARY KEY, path TEXT UNIQUE, title TEXT, author TEXT, format TEXT, cover_path TEXT, preview_filename TEXT, file_size INTEGER, added_at TEXT, updated_at TEXT, category_id TEXT, sha256 TEXT)");
  try { await db.exec("ALTER TABLE books ADD COLUMN preview_filename TEXT"); } catch (e) {}
  try { await db.exec("ALTER TABLE books ADD COLUMN sha256 TEXT"); } catch (e) {}
  try { await db.exec("ALTER TABLE books ADD COLUMN scan_status TEXT DEFAULT 'pending'"); } catch (e) {}
  try { await db.exec("ALTER TABLE books ADD COLUMN txt_encoding TEXT"); } catch (e) {}
  try { await db.exec("ALTER TABLE books ADD COLUMN txt_cache_filename TEXT"); } catch (e) {}
  await db.exec("CREATE TABLE IF NOT EXISTS reading_progress (book_id TEXT PRIMARY KEY, position REAL, page INTEGER, cfi TEXT, updated_at TEXT)");
  await db.exec("CREATE TABLE IF NOT EXISTS category (id TEXT PRIMARY KEY, name TEXT NOT NULL, sort_order INTEGER DEFAULT 0)");
  await db.exec("CREATE TABLE IF NOT EXISTS chapter_index (book_id TEXT NOT NULL, chapter_no INTEGER NOT NULL, title TEXT, location TEXT NOT NULL, hard_split INTEGER NOT NULL DEFAULT 1, PRIMARY KEY(book_id, chapter_no))");
  await db.exec("CREATE TABLE IF NOT EXISTS bookmark (id TEXT PRIMARY KEY, book_id TEXT NOT NULL, bookmark_type TEXT NOT NULL, content_coord TEXT NOT NULL, summary TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)");
  try { await db.exec("PRAGMA user_version = 2"); } catch (e) {}
  return db;
}

function directStat(key, path) {
  try { return fs.stat(key, path); } catch (e) { return null; }
}

async function bookRow(db, bookId) {
  const rows = (await db.query('SELECT * FROM books WHERE id = ?', [String(bookId || '')])).rows || [];
  return rows[0] || null;
}

function shelfItem(row) {
  const stat = directStat(BOOKS_KEY, row.path);
  const coverName = String(row.preview_filename || row.cover_path || '').replace(/\\/g, '/');
  const coverFile = coverName ? base(coverName) : '';
  return {
    id: row.id,
    path: row.path,
    rawPath: row.path,
    title: row.title || titleOf(base(row.path)),
    author: row.author || '',
    format: row.format || formatOf(row.path),
    size: asNumber(row.file_size, 0),
    sha256: row.sha256 || '',
    addedAt: row.added_at || '',
    updatedAt: row.updated_at || '',
    categoryId: row.category_id || null,
    scan_status: row.scan_status || (row.sha256 ? 'ready' : 'pending'),
    position: asNumber(row.position, 0),
    page: asNumber(row.page, 0),
    cfi: row.cfi || '',
    coverPath: coverFile ? '.brookfile/previews/' + coverFile : '',
    has_preview: !!row.preview_filename,
    available: !!stat && stat.type === 'file'
  };
}

export async function browse(payload) {
  let rel = String((payload || {}).path || '').replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
  if (rel.includes('..') || rel.startsWith('/')) bad('路径非法', 'PATH_INVALID');
  let items = [];
  try {
    items = fs.list(BOOKS_KEY, rel);
  } catch (e) {
    bad('目录不存在', 'PATH_NOT_FOUND');
  }
  return {
    success: true,
    files: items.filter(function (item) { return item && item.name && !String(item.name).startsWith('.'); }).map(function (item) {
      return {
        name: String(item.name),
        file_type: item.type === 'dir' ? 'directory' : (item.type === 'file' ? 'file' : 'other'),
        size: asNumber(item.size, 0),
        modified: item.mtime || ''
      };
    })
  };
}

export async function listBooks() {
  const db = await openDb();
  const page = await db.query(
    "SELECT b.id, b.path, b.title, b.author, b.format, b.file_size, b.added_at, b.updated_at, b.category_id, b.sha256, b.cover_path, b.preview_filename, b.scan_status, COALESCE(p.position, 0) AS position, COALESCE(p.page, 0) AS page, p.cfi, p.updated_at AS progress_at FROM books b LEFT JOIN reading_progress p ON p.book_id = b.id ORDER BY COALESCE(b.added_at, '') DESC"
  );
  const rows = page.rows || [];
  const books = rows.map(shelfItem);
  const categoryRows = (await db.query('SELECT id, name, sort_order FROM category ORDER BY sort_order, name')).rows || [];
  return { books: books.filter(function (b) { return b.format; }), categories: categoryRows, missing: books.filter(function (b) { return !b.available; }).length };
}

function makeBookId(path) {
  return 'book-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10) + '-' + encodeURIComponent(path).replace(/%/g, '_').slice(0, 40);
}

export async function shelfAdd(payload) {
  const items = Array.isArray(payload.items) ? payload.items : [];
  if (!items.length) bad('没有待加入的书籍');
  const db = await openDb();
  const added = [];
  const duplicates = [];
  const rejected = [];
  const scanIds = [];
  for (const item of items) {
    let path = '';
    try {
      path = safeRel(item && item.path);
    } catch (e) {
      rejected.push({ path: String(item && item.path || ''), reason: 'PATH_INVALID' });
      continue;
    }
    let stat = null;
    try { stat = fs.stat(BOOKS_KEY, path); } catch (e) {}
    if (!stat || stat.type !== 'file') {
      rejected.push({ path, reason: 'NOT_FOUND' });
      continue;
    }
    const format = formatOf(path);
    if (!format) {
      rejected.push({ path, reason: 'FORMAT_UNSUPPORTED' });
      continue;
    }
    const existing = (await db.query('SELECT id FROM books WHERE path = ?', [path])).rows || [];
    if (existing.length) {
      duplicates.push({ path, title: titleOf(base(path)) });
      continue;
    }
    const id = makeBookId(path);
    const title = titleOf(base(path));
    await db.exec(
      "INSERT INTO books (id, path, title, author, format, file_size, added_at, updated_at, category_id, scan_status) VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULL, 'pending')",
      [id, path, title, '', format, stat.size || 0, nowSql(), nowSql()]
    );
    added.push({ id, title, format });
    scanIds.push(id);
  }
  let batchId = null;
  if (scanIds.length) {
    batchId = (await background.submit('scanBooks', { ids: scanIds })).job_id;
  }
  return { added, duplicates, rejected, batch_id: batchId };
}

export async function scanBooks(payload) {
  const ids = Array.isArray(payload.ids) ? payload.ids : [];
  const db = await openDb();
  let completed = 0;
  let failed = 0;
  for (const id of ids) {
    const row = await bookRow(db, id);
    if (!row) {
      completed += 1;
      continue;
    }
    try {
      const result = hash.file(BOOKS_KEY, row.path);
      const total = ids.length;
      completed += 1;
      await db.exec("UPDATE books SET sha256 = ?, file_size = ?, scan_status = 'ready', updated_at = ? WHERE id = ?", [result.hash, result.size, nowSql(), id]);
      push.send({ job_id: payload.job_id, progress: { total, completed, failed, current_book: row.title || base(row.path) } });
    } catch (e) {
      failed += 1;
      completed += 1;
      await db.exec("UPDATE books SET scan_status = 'failed', updated_at = ? WHERE id = ?", [nowSql(), id]);
      log.warn('扫描书籍失败 ' + row.path + ': ' + (e && e.message ? e.message : e));
    }
  }
  return { added: ids.length, failed };
}

export async function scanProgress(payload) {
  const batchId = String(payload.batchId || '');
  if (!batchId) bad('缺少 batchId');
  const status = await background.status(batchId);
  const progress = status && status.progress && typeof status.progress === 'object' ? status.progress : {};
  return {
    is_running: status && (status.state === 'queued' || status.state === 'running'),
    total: asNumber(progress.total, 0),
    completed: asNumber(progress.completed, 0),
    failed: asNumber(progress.failed, 0),
    current_book: progress.current_book || null,
    state: status ? status.state : 'missing'
  };
}

function walkDiscover(rel, files) {
  if (files.length >= MAX_SCAN) return;
  for (const item of fs(BOOKS_KEY).list(rel)) {
    if (item.type === 'dir') {
      if (item.name.startsWith('.') || item.name === 'attachment') continue;
      walkDiscover(item.path, files);
    } else {
      const format = formatOf(item.name);
      if (format) files.push({ path: item.path, format, title: titleOf(item.name), file_size: asNumber(item.size, 0) });
    }
  }
}

export async function scanDiscover(payload) {
  const root = String(payload.path || '').replace(/\\/g, '/').replace(/^\/+/, '');
  const files = [];
  if (root) {
    for (const item of fs(BOOKS_KEY).list(root)) {
      if (item.type === 'dir') {
        if (!item.name.startsWith('.') && item.name !== 'attachment') walkDiscover(item.path, files);
      } else {
        const format = formatOf(item.name);
        if (format) files.push({ path: item.path, format, title: titleOf(item.name), file_size: asNumber(item.size, 0) });
      }
    }
  } else {
    walkDiscover('', files);
  }
  return { files };
}

export async function shelfRemove(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row) bad('书籍不存在', 'BOOK_NOT_FOUND');
  const preview = base(row.preview_filename || row.cover_path || '');
  if (preview) { try { fs(META_KEY).delete('.brookfile/previews/' + preview); } catch (e) {} }
  const cache = base(row.txt_cache_filename || '');
  if (cache) { try { fs(META_KEY).delete('.brookfile/cache/' + cache); } catch (e) {} }
  await db.exec('DELETE FROM books WHERE id = ?', [id]);
  await db.exec('DELETE FROM reading_progress WHERE book_id = ?', [id]);
  await db.exec('DELETE FROM chapter_index WHERE book_id = ?', [id]);
  await db.exec('DELETE FROM bookmark WHERE book_id = ?', [id]);
  return { ok: true };
}

export async function shelfRelink(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row) bad('书籍不存在', 'BOOK_NOT_FOUND');
  let newPath = '';
  try { newPath = safeRel(payload.newPath); } catch (e) { bad('路径非法', 'INVALID_FILE_PATH'); }
  if (!newPath) bad('缺少文件路径', 'FILE_NOT_FOUND');
  const stat = directStat(BOOKS_KEY, newPath);
  if (!stat || stat.type !== 'file') bad('文件不存在', 'FILE_NOT_FOUND');
  const result = hash.file(BOOKS_KEY, newPath);
  await db.exec("UPDATE books SET path = ?, file_size = ?, sha256 = ?, scan_status = 'ready', updated_at = ? WHERE id = ?", [newPath, result.size, result.hash, nowSql(), id]);
  return { ok: true, path: newPath };
}

export async function bookMeta(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row) bad('书籍不存在', 'BOOK_NOT_FOUND');
  const item = shelfItem(row);
  const stat = directStat(BOOKS_KEY, row.path);
  let sourceStatus = 'file_not_found';
  if (stat && stat.type === 'file') {
    sourceStatus = 'content_changed';
    try {
      const current = hash.file(BOOKS_KEY, row.path);
      if (current.hash === (row.sha256 || '') && current.size === asNumber(row.file_size, 0)) sourceStatus = 'ok';
    } catch (e) {
      sourceStatus = 'file_not_found';
    }
  }
  const chapterRows = (await db.query('SELECT chapter_no, title, location, hard_split FROM chapter_index WHERE book_id = ? ORDER BY chapter_no', [id])).rows || [];
  return {
    success: true,
    book: Object.assign({}, item, { source_path: row.path, scan_status: row.scan_status || 'ready' }),
    chapters: chapterRows.map(function (c) {
      return { chapter_no: c.chapter_no, title: c.title, location: String(c.location), hard_split: !!c.hard_split };
    }),
    source_status: sourceStatus
  };
}

export async function downloadBook(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row) bad('书籍不存在', 'BOOK_NOT_FOUND');
  let path = row.path;
  if (row.format === 'txt' && row.txt_cache_filename) {
    const cache = '.brookfile/cache/' + row.txt_cache_filename;
    if (directStat(META_KEY, cache)) path = cache;
  }
  if (!directStat(BOOKS_KEY, path) && !directStat(META_KEY, path)) bad('源文件不存在', 'FILE_NOT_FOUND');
  const key = path.startsWith('.brookfile/') ? META_KEY : BOOKS_KEY;
  return fileRef(key, path, { name: base(row.path), mime: row.format === 'txt' ? 'text/plain; charset=utf-8' : mimeOf(row.path) });
}

export async function previewGet(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row || !row.preview_filename) bad('封面不存在', 'PREVIEW_NOT_FOUND');
  const path = '.brookfile/previews/' + base(row.preview_filename);
  if (!directStat(META_KEY, path)) bad('封面文件不存在', 'PREVIEW_NOT_FOUND');
  return fileRef(META_KEY, path, { name: base(path), mime: 'image/png' });
}

export async function prepareCover(payload) {
  const id = String(payload.bookId || '');
  if (!id) bad('缺少书籍标识');
  const name = id + '.jpg';
  return uploadRef(META_KEY, '.brookfile/previews/' + name, { name: name, create: true });
}

export async function setCover(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  if (!id) bad('缺少书籍标识');
  await db.exec('UPDATE books SET preview_filename = ?, updated_at = ? WHERE id = ?', [id + '.jpg', nowSql(), id]);
  return { ok: true };
}

export async function saveProgress(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  const slot = Math.max(1, asNumber(payload.slot, 1));
  const coord = String(payload.coord || '');
  if (!bookId || !coord) bad('进度信息不完整');
  const type = 'progress_' + slot;
  const existing = (await db.query('SELECT id FROM bookmark WHERE book_id = ? AND bookmark_type = ?', [bookId, type])).rows || [];
  if (existing.length) {
    await db.exec('UPDATE bookmark SET content_coord = ?, summary = ?, updated_at = ? WHERE id = ?', [coord, payload.summary || null, nowSql(), existing[0].id]);
  } else {
    await db.exec('INSERT INTO bookmark (id, book_id, bookmark_type, content_coord, summary, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)', ['bm-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8), bookId, type, coord, payload.summary || null, nowSql(), nowSql()]);
  }
  await db.exec('INSERT INTO reading_progress (book_id, position, page, cfi, updated_at) VALUES (?, 0, ?, ?, ?) ON CONFLICT(book_id) DO UPDATE SET page = excluded.page, cfi = excluded.cfi, updated_at = excluded.updated_at', [bookId, asNumber(payload.page, 0), coord, nowSql()]);
  return { ok: true };
}

export async function getProgress(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  if (!bookId) bad('缺少书籍标识');
  const rows = (await db.query("SELECT bookmark_type, content_coord, summary, updated_at FROM bookmark WHERE book_id = ? AND bookmark_type LIKE 'progress_%' ORDER BY updated_at DESC", [bookId])).rows || [];
  return {
    slots: rows.map(function (row) {
      return { slot: asNumber(String(row.bookmark_type).replace('progress_', ''), 1), content_coord: row.content_coord, summary: row.summary, updated_at: row.updated_at };
    }),
    slots_total: 3
  };
}

export async function bookmarkAdd(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  const coord = String(payload.coord || '').trim();
  if (!bookId || !coord) bad('书签信息不完整');
  const id = 'bm-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
  await db.exec("INSERT INTO bookmark (id, book_id, bookmark_type, content_coord, summary, created_at, updated_at) VALUES (?, ?, 'free', ?, ?, ?, ?)", [id, bookId, coord, String(payload.summary || '').trim().slice(0, 120), nowSql(), nowSql()]);
  return { id };
}

export async function bookmarkList(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  if (!bookId) bad('缺少书籍标识');
  const rows = (await db.query("SELECT id, content_coord, summary, created_at FROM bookmark WHERE book_id = ? AND bookmark_type = 'free' ORDER BY created_at ASC", [bookId])).rows || [];
  return { bookmarks: rows };
}

export async function bookmarkRemove(payload) {
  const db = await openDb();
  const id = String(payload.id || '');
  if (!id) bad('缺少书签标识');
  await db.exec('DELETE FROM bookmark WHERE id = ?', [id]);
  return { ok: true };
}

export async function categoryList() {
  const db = await openDb();
  return { categories: (await db.query('SELECT id, name, sort_order FROM category ORDER BY sort_order, name')).rows || [] };
}

export async function categoryAdd(payload) {
  const name = String(payload.name || '').trim().slice(0, 40);
  if (!name) bad('分类名称不能为空');
  const db = await openDb();
  const existing = (await db.query('SELECT id FROM category WHERE name = ?', [name])).rows || [];
  if (existing.length) bad('分类名称已存在');
  const id = 'cat-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
  await db.exec('INSERT INTO category (id, name, sort_order) VALUES (?, ?, ?)', [id, name, Date.now()]);
  return { id, name };
}

export async function categoryRename(payload) {
  const id = String(payload.id || '');
  const name = String(payload.name || '').trim().slice(0, 40);
  if (!id) bad('缺少分类标识');
  if (!name) bad('分类名称不能为空');
  const db = await openDb();
  const existing = (await db.query('SELECT id FROM category WHERE name = ? AND id <> ?', [name, id])).rows || [];
  if (existing.length) bad('分类名称已存在');
  await db.exec('UPDATE category SET name = ? WHERE id = ?', [name, id]);
  return { ok: true };
}

export async function categoryRemove(payload) {
  const id = String(payload.id || '');
  if (!id) bad('缺少分类标识');
  const db = await openDb();
  await db.exec('UPDATE books SET category_id = NULL WHERE category_id = ?', [id]);
  await db.exec('DELETE FROM category WHERE id = ?', [id]);
  return { ok: true };
}

export async function categoryMoveBook(payload) {
  const bookId = String(payload.bookId || '');
  const categoryId = payload.categoryId || null;
  if (!bookId) bad('缺少书籍标识');
  const db = await openDb();
  await db.exec('UPDATE books SET category_id = ?, updated_at = ? WHERE id = ?', [categoryId, nowSql(), bookId]);
  return { ok: true };
}

function noteName(value) {
  const name = String(value || '').replace(/\\/g, '/').replace(/\.md$/i, '');
  if (!name || name.includes('/') || name === '.' || name === '..' || name.length > 80) bad('笔记名非法', 'INVALID_NOTE_NAME');
  return name;
}

function notesDir(bookId) {
  const id = String(bookId || '');
  if (!id || id.includes('/') || id.includes('\\') || id.includes('..')) bad('书籍标识非法');
  return 'notes/' + id;
}

export async function noteList(payload) {
  const dir = notesDir(payload.bookId);
  let items = [];
  try { items = fs(META_KEY).list(dir); } catch (e) { items = []; }
  const notes = [];
  for (const item of items) {
    if (item.type !== 'file' || !/\.md$/i.test(item.name)) continue;
    notes.push({ name: item.name, title: item.name.replace(/\.md$/i, ''), updated_at: Math.floor((Date.parse(item.mtime || '') || 0) / 1000), size: asNumber(item.size, 0) });
  }
  notes.sort(function (a, b) { return b.updated_at - a.updated_at; });
  return { notes };
}

export async function noteRead(payload) {
  const name = noteName(payload.name);
  const path = notesDir(payload.bookId) + '/' + name + '.md';
  if (!directStat(META_KEY, path)) bad('笔记不存在', 'NOTE_NOT_FOUND');
  return { content: fs.read(META_KEY, path) };
}

export async function noteCreate(payload) {
  const name = noteName(payload.name);
  const dir = notesDir(payload.bookId);
  const path = dir + '/' + name + '.md';
  if (directStat(META_KEY, path)) bad('笔记已存在', 'NOTE_ALREADY_EXISTS');
  fs(META_KEY).mkdir(dir);
  fs.write(META_KEY, path, '');
  return { name: name + '.md', title: name };
}

export async function noteRename(payload) {
  const name = noteName(payload.name);
  const newName = noteName(payload.newName);
  const dir = notesDir(payload.bookId);
  const oldPath = dir + '/' + name + '.md';
  const newPath = dir + '/' + newName + '.md';
  if (!directStat(META_KEY, oldPath)) bad('笔记不存在', 'NOTE_NOT_FOUND');
  if (newName === name) return { name: name + '.md', title: name };
  if (directStat(META_KEY, newPath)) bad('笔记已存在', 'NOTE_ALREADY_EXISTS');
  fs.rename(META_KEY, oldPath, newName + '.md');
  try { fs.rename(META_KEY, dir + '/' + name + '.yjs', newName + '.yjs'); } catch (e) {}
  return { name: newName + '.md', title: newName };
}

export async function noteDelete(payload) {
  const name = noteName(payload.name);
  const dir = notesDir(payload.bookId);
  const path = dir + '/' + name + '.md';
  if (!directStat(META_KEY, path)) bad('笔记不存在', 'NOTE_NOT_FOUND');
  fs(META_KEY).delete(path);
  try { fs(META_KEY).delete(dir + '/' + name + '.yjs'); } catch (e) {}
  return { ok: true };
}

export async function prepareNoteAsset(payload) {
  const dir = notesDir(payload.bookId);
  const name = String(payload.assetName || '').replace(/[\\/]/g, '');
  if (!name || !/\.(png|jpg|jpeg|webp)$/i.test(name)) bad('资产名非法', 'INVALID_ASSET_NAME');
  return uploadRef(META_KEY, dir + '/assets/' + name, { name: name, create: true });
}

export async function noteAsset(payload) {
  const name = String(payload.name || '').replace(/[\\/]/g, '');
  if (!name) bad('资产名非法', 'INVALID_ASSET_NAME');
  const path = notesDir(payload.bookId) + '/assets/' + name;
  if (!directStat(META_KEY, path)) bad('资产不存在', 'NOTE_ASSET_NOT_FOUND');
  return fileRef(META_KEY, path, { name: name, mime: /\.png$/i.test(name) ? 'image/png' : 'image/jpeg' });
}

export function init() {
  return { ok: true };
}
