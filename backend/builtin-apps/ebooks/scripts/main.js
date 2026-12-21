import { fs, sqlite, text, log, fileRef, uploadRef, hash, background, push, channel } from 'bf';

const META_KEY = 'library';
const BOOKS_KEY = 'books';
const DB_PATH = '.brookfile/metadata.db';
const BOOK_EXT = ['.epub', '.pdf', '.txt'];
const MAX_SCAN = 1200;
const TXT_INDEX_VERSION = 2;
const TXT_SAMPLE_BYTES = 64 * 1024;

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

function timeMs(value) {
  if (!value) return 0;
  const raw = String(value).trim();
  if (!raw) return 0;
  const iso = raw.includes('T') ? raw : raw.replace(' ', 'T') + (/[zZ]|[+-]\d\d:?\d\d$/.test(raw) ? '' : 'Z');
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : 0;
}

function progressNewer(aMs, aClient, bMs, bClient) {
  if (aMs !== bMs) return aMs > bMs;
  const ac = String(aClient || '');
  const bc = String(bClient || '');
  if (ac !== bc) return ac > bc;
  return false;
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
  try { await db.exec("ALTER TABLE books ADD COLUMN txt_index_version INTEGER DEFAULT 0"); } catch (e) {}
  await db.exec("CREATE TABLE IF NOT EXISTS reading_progress (book_id TEXT PRIMARY KEY, position REAL, page INTEGER, cfi TEXT, updated_at TEXT)");
  try { await db.exec("ALTER TABLE reading_progress ADD COLUMN summary TEXT"); } catch (e) {}
  try { await db.exec("ALTER TABLE reading_progress ADD COLUMN updated_at_ms INTEGER"); } catch (e) {}
  try { await db.exec("ALTER TABLE reading_progress ADD COLUMN client_id TEXT"); } catch (e) {}
  try { await db.exec("ALTER TABLE reading_progress ADD COLUMN version INTEGER DEFAULT 0"); } catch (e) {}
  try { await db.exec("ALTER TABLE reading_progress ADD COLUMN slot INTEGER DEFAULT 1"); } catch (e) {}
  await db.exec("CREATE TABLE IF NOT EXISTS category (id TEXT PRIMARY KEY, name TEXT NOT NULL, sort_order INTEGER DEFAULT 0)");
  await db.exec("CREATE TABLE IF NOT EXISTS chapter_index (book_id TEXT NOT NULL, chapter_no INTEGER NOT NULL, title TEXT, location TEXT NOT NULL, hard_split INTEGER NOT NULL DEFAULT 1, PRIMARY KEY(book_id, chapter_no))");
  await db.exec("CREATE TABLE IF NOT EXISTS bookmark (id TEXT PRIMARY KEY, book_id TEXT NOT NULL, bookmark_type TEXT NOT NULL, content_coord TEXT NOT NULL, summary TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)");
  try { await db.exec("ALTER TABLE bookmark ADD COLUMN updated_at_ms INTEGER"); } catch (e) {}
  try { await db.exec("ALTER TABLE bookmark ADD COLUMN client_id TEXT"); } catch (e) {}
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

function servedBookPath(row) {
  if (row.format === 'txt' && row.txt_cache_filename) {
    const cache = '.brookfile/cache/' + row.txt_cache_filename;
    if (directStat(META_KEY, cache)) return { key: META_KEY, path: cache };
  }
  return { key: BOOKS_KEY, path: row.path };
}

function utf8ByteLength(text) {
  let bytes = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code < 0x80) bytes += 1;
    else if (code < 0x800) bytes += 2;
    else if (code >= 0xD800 && code <= 0xDBFF && i + 1 < text.length) {
      const next = text.charCodeAt(i + 1);
      if (next >= 0xDC00 && next <= 0xDFFF) { bytes += 4; i++; continue; }
      bytes += 3;
    } else bytes += 3;
  }
  return bytes;
}

function normalizeEncoding(value) {
  const raw = String(value || '').trim().toLowerCase().replace(/_/g, '-');
  if (!raw || raw === 'utf8' || raw === 'utf-8') return 'utf-8';
  if (raw === 'gbk' || raw === 'gb2312' || raw === 'gb-2312' || raw === 'gb18030') return 'gb18030';
  return raw;
}

function detectTxtEncoding(path) {
  try {
    const stream = fs.createReadStream(BOOKS_KEY, path, { encoding: 'base64', highWaterMark: TXT_SAMPLE_BYTES });
    const sample = stream.read();
    stream.close();
    if (!sample) return 'utf-8';
    return normalizeEncoding(text.detectEncoding(sample));
  } catch (e) {
    log.warn('检测 TXT 编码失败 ' + path + ': ' + (e && e.message ? e.message : e));
    return 'utf-8';
  }
}

function txtHeadingTitle(line, lineByteOffset) {
  let value = lineByteOffset === 0 ? line.replace(/^\uFEFF/, '') : line;
  value = value.replace(/\r$/, '');
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 100) return '';
  if (trimmed.charAt(0) !== '第' && !trimmed.startsWith('Chapter') && !trimmed.startsWith('CHAPTER')) return '';
  if (/^[ \t]*第[零一二三四五六七八九十百千万两0-9]+[章回节卷](?:[\s:：、.．\-]|$)/.test(value)) return trimmed.slice(0, 120);
  if (/^[ \t]*(?:Chapter|CHAPTER)\s+\d+(?:[\s:：.．\-]|$)/.test(value)) return trimmed.slice(0, 120);
  return '';
}

async function rebuildTxtIndex(db, row, encoding) {
  const target = servedBookPath(row);
  const enc = target.key === META_KEY ? 'utf-8' : normalizeEncoding(encoding || row.txt_encoding || 'utf-8');
  const stream = fs.createReadStream(target.key, target.path, { encoding: enc, highWaterMark: 256 * 1024 });
  const MAX_PENDING_CHARS = 64 * 1024;
  const headings = [];
  const hard = [];
  let pending = '';
  let pendingStart = 0;
  let pendingCont = false;
  let restBase = 0;
  let charTotal = 0;
  let hardStartByte = 0;
  let hardStartChar = 0;
  const utf8 = enc === 'utf-8';
  const rawByteLength = utf8
    ? function (value) { return utf8ByteLength(value); }
    : function (value) { return text.byteLengths([value], enc)[0] || 0; };

  function recordHard(startByte) {
    if (headings.length) return;
    if (charTotal - hardStartChar >= 6000 && startByte > hardStartByte) {
      const endChar = charTotal;
      hard.push({ title: '段落 ' + (hardStartChar + 1) + '-' + endChar, location: hardStartByte });
      hardStartByte = startByte;
      hardStartChar = charTotal;
    }
  }

  function scanHeading(clean, startByte) {
    const c0 = clean.charCodeAt(0);
    if (c0 === 0x7B2C || c0 === 32 || c0 === 9 || c0 === 67 || c0 === 99 || (startByte === 0 && c0 === 0xFEFF)) {
      const title = txtHeadingTitle(clean, startByte);
      if (title) {
        headings.push({ title, location: startByte });
        if (headings.length === 1) hard.length = 0;
      }
    }
  }

  function scanLine(line, startByte, allowHeading) {
    const clean = line.endsWith('\r') ? line.slice(0, -1) : line;
    if (allowHeading) scanHeading(clean, startByte);
    recordHard(startByte);
    charTotal += clean.length + 1;
  }

  function scanFragment(fragment, startByte, allowHeading) {
    if (allowHeading) scanHeading(fragment, startByte);
    recordHard(startByte);
    charTotal += fragment.length;
  }

  let chunk;
  while ((chunk = stream.read()) !== null) {
    const chunkBytes = stream.bytesRead - restBase;
    if (!chunk) {
      restBase += chunkBytes;
      continue;
    }
    const parts = chunk.split('\n');
    const trailing = parts.pop();
    const lineBytes = !utf8 && parts.length
      ? text.byteLengths(parts.map(function (part) { return part + '\n'; }), enc)
      : null;
    let restByte = restBase;
    for (let i = 0; i < parts.length; i++) {
      const seg = parts[i];
      const continued = pendingCont || pending.length > 0;
      const fullLine = pending + seg;
      const lineStart = continued ? pendingStart : restByte;
      scanLine(fullLine, lineStart, !pendingCont);
      restByte += utf8 ? utf8ByteLength(seg) + 1 : lineBytes[i];
      pending = '';
      pendingCont = false;
      pendingStart = restByte;
    }
    if (trailing) {
      if (!pending && !pendingCont) pendingStart = restByte;
      const combined = pending + trailing;
      if (combined.length > MAX_PENDING_CHARS) {
        let offset = 0;
        let fragStart = pendingStart;
        while (combined.length - offset > MAX_PENDING_CHARS) {
          let cut = offset + MAX_PENDING_CHARS;
          const code = combined.charCodeAt(cut - 1);
          if (code >= 0xD800 && code <= 0xDBFF) cut -= 1;
          const fragment = combined.slice(offset, cut);
          scanFragment(fragment, fragStart, !pendingCont);
          fragStart += rawByteLength(fragment);
          pendingCont = true;
          offset = cut;
        }
        pending = combined.slice(offset);
        pendingStart = fragStart;
      } else {
        pending = combined;
      }
    }
    restBase += chunkBytes;
  }
  if (pending) scanLine(pending, pendingStart, !pendingCont);

  let chapters = headings;
  let hardSplit = 0;
  if (!chapters.length) {
    if (hard.length) {
      const lastEnd = Math.max(hardStartChar + 1, charTotal);
      hard.push({ title: '段落 ' + (hardStartChar + 1) + '-' + lastEnd, location: hardStartByte });
    } else {
      hard.push({ title: '全文', location: 0 });
    }
    chapters = hard;
    hardSplit = 1;
  }
  await db.exec('DELETE FROM chapter_index WHERE book_id = ?', [row.id]);
  const BATCH = 100;
  for (let base = 0; base < chapters.length; base += BATCH) {
    const part = chapters.slice(base, base + BATCH);
    const placeholders = part.map(() => '(?, ?, ?, ?, ?)').join(',');
    const params = [];
    for (let j = 0; j < part.length; j++) {
      const item = part[j];
      params.push(row.id, base + j + 1, item.title, String(item.location), hardSplit);
    }
    await db.exec('INSERT INTO chapter_index (book_id, chapter_no, title, location, hard_split) VALUES ' + placeholders, params);
  }
  await db.exec('UPDATE books SET txt_index_version = ? WHERE id = ?', [TXT_INDEX_VERSION, row.id]);
  return chapters.length;
}

async function ensureTxtIndex(db, row) {
  if (!row || row.format !== 'txt') return;
  const version = asNumber(row.txt_index_version, 0);
  let encoding = normalizeEncoding(row.txt_encoding || '');
  if (version < TXT_INDEX_VERSION || !row.txt_encoding) {
    encoding = detectTxtEncoding(row.path);
    await db.exec('UPDATE books SET txt_encoding = ? WHERE id = ?', [encoding, row.id]);
    row.txt_encoding = encoding;
    if (version < TXT_INDEX_VERSION) {
      await db.exec('DELETE FROM chapter_index WHERE book_id = ?', [row.id]);
    }
  } else {
    const rows = (await db.query('SELECT chapter_no FROM chapter_index WHERE book_id = ? LIMIT 1', [row.id])).rows || [];
    if (rows.length) return;
  }
  try {
    await rebuildTxtIndex(db, row, encoding);
    row.txt_index_version = TXT_INDEX_VERSION;
  } catch (e) {
    log.warn('生成 TXT 索引失败 ' + row.path + ': ' + (e && e.message ? e.message : e));
  }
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
    txt_encoding: (row.format || formatOf(row.path)) === 'txt' ? normalizeEncoding(row.txt_encoding || 'utf-8') : '',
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
    "SELECT b.id, b.path, b.title, b.author, b.format, b.file_size, b.added_at, b.updated_at, b.category_id, b.sha256, b.cover_path, b.preview_filename, b.scan_status, b.txt_encoding, COALESCE(p.position, 0) AS position, COALESCE(p.page, 0) AS page, p.cfi, p.updated_at AS progress_at FROM books b LEFT JOIN reading_progress p ON p.book_id = b.id ORDER BY COALESCE(b.added_at, '') DESC"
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
    const txtEncoding = format === 'txt' ? detectTxtEncoding(path) : null;
    await db.exec(
      "INSERT INTO books (id, path, title, author, format, file_size, added_at, updated_at, category_id, scan_status, txt_encoding) VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULL, 'pending', ?)",
      [id, path, title, '', format, stat.size || 0, nowSql(), nowSql(), txtEncoding]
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
      let txtEncoding = row.txt_encoding;
      if (row.format === 'txt') {
        txtEncoding = normalizeEncoding(row.txt_encoding || detectTxtEncoding(row.path));
        await db.exec("UPDATE books SET sha256 = ?, file_size = ?, scan_status = 'ready', updated_at = ?, txt_encoding = ? WHERE id = ?", [result.hash, result.size, nowSql(), txtEncoding, id]);
        await db.exec('UPDATE books SET txt_index_version = 0 WHERE id = ?', [id]);
        try { await rebuildTxtIndex(db, Object.assign({}, row, { sha256: result.hash, file_size: result.size, txt_encoding: txtEncoding }), txtEncoding); } catch (e) { log.warn('生成 TXT 索引失败 ' + row.path + ': ' + (e && e.message ? e.message : e)); }
      } else {
        await db.exec("UPDATE books SET sha256 = ?, file_size = ?, scan_status = 'ready', updated_at = ? WHERE id = ?", [result.hash, result.size, nowSql(), id]);
      }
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
  if (row.format === 'txt') {
    const txtEncoding = detectTxtEncoding(newPath);
    await db.exec("UPDATE books SET path = ?, file_size = ?, sha256 = ?, scan_status = 'ready', updated_at = ?, txt_encoding = ? WHERE id = ?", [newPath, result.size, result.hash, nowSql(), txtEncoding, id]);
    await db.exec('UPDATE books SET txt_index_version = 0 WHERE id = ?', [id]);
    await db.exec('DELETE FROM chapter_index WHERE book_id = ?', [id]);
  } else {
    await db.exec("UPDATE books SET path = ?, file_size = ?, sha256 = ?, scan_status = 'ready', updated_at = ? WHERE id = ?", [newPath, result.size, result.hash, nowSql(), id]);
  }
  return { ok: true, path: newPath };
}

export async function bookMeta(payload) {
  const db = await openDb();
  const id = String(payload.bookId || '');
  const row = id ? await bookRow(db, id) : null;
  if (!row) bad('书籍不存在', 'BOOK_NOT_FOUND');
  await ensureTxtIndex(db, row);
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
  const served = servedBookPath(row);
  const servedStat = directStat(served.key, served.path);
  const servedEncoding = row.format === 'txt' ? (served.key === META_KEY ? 'utf-8' : normalizeEncoding(row.txt_encoding || 'utf-8')) : item.txt_encoding;
  return {
    success: true,
    book: Object.assign({}, item, { txt_encoding: servedEncoding, source_path: row.path, scan_status: row.scan_status || 'ready', read_size: servedStat ? asNumber(servedStat.size, item.size) : item.size }),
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
  const served = servedBookPath(row);
  if (!directStat(served.key, served.path)) bad('源文件不存在', 'FILE_NOT_FOUND');
  const charset = served.key === META_KEY ? 'utf-8' : normalizeEncoding(row.txt_encoding || 'utf-8');
  return fileRef(served.key, served.path, { name: base(row.path), mime: row.format === 'txt' ? 'text/plain; charset=' + charset : mimeOf(row.path) });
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

async function progressSlots(db, bookId) {
  const rows = (await db.query('SELECT bookmark_type, content_coord, summary, updated_at, updated_at_ms, client_id FROM bookmark WHERE book_id = ? AND bookmark_type LIKE \'progress_%\'', [bookId])).rows || [];
  const slots = rows.map(function (row) {
    const updatedMs = row.updated_at_ms != null ? asNumber(row.updated_at_ms, 0) : timeMs(row.updated_at);
    return {
      slot: asNumber(String(row.bookmark_type).replace('progress_', ''), 1),
      content_coord: row.content_coord,
      summary: row.summary,
      updated_at: row.updated_at,
      updated_at_ms: updatedMs,
      client_id: row.client_id || ''
    };
  });
  slots.sort(function (a, b) {
    if (a.updated_at_ms !== b.updated_at_ms) return b.updated_at_ms - a.updated_at_ms;
    if (a.client_id !== b.client_id) return a.client_id < b.client_id ? 1 : -1;
    return 0;
  });
  return slots;
}

async function canonicalProgress(db, bookId, slots) {
  const rows = (await db.query('SELECT book_id, page, cfi, summary, updated_at, updated_at_ms, client_id, version, slot FROM reading_progress WHERE book_id = ?', [bookId])).rows || [];
  const row = rows[0];
  if (row && row.cfi) {
    const updatedMs = row.updated_at_ms != null ? asNumber(row.updated_at_ms, 0) : timeMs(row.updated_at);
    return {
      coord: row.cfi,
      summary: row.summary || null,
      page: asNumber(row.page, 0),
      updated_at: row.updated_at || '',
      updated_at_ms: updatedMs,
      client_id: row.client_id || '',
      version: asNumber(row.version, 0),
      slot: Math.max(1, asNumber(row.slot, 1))
    };
  }
  const latest = slots && slots[0];
  if (!latest || !latest.content_coord) return null;
  return {
    coord: latest.content_coord,
    summary: latest.summary || null,
    page: 0,
    updated_at: latest.updated_at || '',
    updated_at_ms: latest.updated_at_ms || 0,
    client_id: latest.client_id || '',
    version: 0,
    slot: Math.max(1, asNumber(latest.slot, 1))
  };
}

export async function saveProgress(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  const slot = Math.max(1, Math.trunc(asNumber(payload.slot, 1)));
  const coord = String(payload.coord || '');
  if (!bookId || !coord) bad('进度信息不完整');
  const incomingMs = Math.trunc(asNumber(payload.updatedAtMs, 0)) || Date.now();
  const clientId = String(payload.clientId || '');
  const beforeSlots = await progressSlots(db, bookId);
  const current = await canonicalProgress(db, bookId, beforeSlots);
  if (current && current.coord && !progressNewer(incomingMs, clientId, current.updated_at_ms, current.client_id)) {
    return {
      ok: true,
      applied: false,
      stale: true,
      progress: current,
      slots: beforeSlots,
      slots_total: 3,
      server_time_ms: Date.now()
    };
  }
  const type = 'progress_' + slot;
  const now = nowSql();
  const summary = payload.summary || null;
  const existing = (await db.query('SELECT id FROM bookmark WHERE book_id = ? AND bookmark_type = ?', [bookId, type])).rows || [];
  if (existing.length) {
    await db.exec('UPDATE bookmark SET content_coord = ?, summary = ?, updated_at = ?, updated_at_ms = ?, client_id = ? WHERE id = ?', [coord, summary, now, incomingMs, clientId, existing[0].id]);
  } else {
    await db.exec('INSERT INTO bookmark (id, book_id, bookmark_type, content_coord, summary, created_at, updated_at, updated_at_ms, client_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)', ['bm-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 8), bookId, type, coord, summary, now, now, incomingMs, clientId]);
  }
  await db.exec(
    'INSERT INTO reading_progress (book_id, position, page, cfi, summary, updated_at, updated_at_ms, client_id, version, slot) VALUES (?, 0, ?, ?, ?, ?, ?, ?, 1, ?) ' +
    'ON CONFLICT(book_id) DO UPDATE SET page = excluded.page, cfi = excluded.cfi, summary = excluded.summary, updated_at = excluded.updated_at, updated_at_ms = excluded.updated_at_ms, client_id = excluded.client_id, version = COALESCE(reading_progress.version, 0) + 1, slot = excluded.slot',
    [bookId, asNumber(payload.page, 0), coord, summary, now, incomingMs, clientId, slot]
  );
  const slots = await progressSlots(db, bookId);
  const progress = await canonicalProgress(db, bookId, slots);
  const serverTime = Date.now();
  const result = {
    ok: true,
    applied: true,
    stale: false,
    progress: progress,
    slots: slots,
    slots_total: 3,
    server_time_ms: serverTime
  };
  try {
    channel.broadcast('ebooks', {
      type: 'progress',
      bookId: bookId,
      progress: progress,
      slots: slots,
      slots_total: 3,
      server_time_ms: serverTime
    });
  } catch (e) {}
  return result;
}

export async function getProgress(payload) {
  const db = await openDb();
  const bookId = String(payload.bookId || '');
  if (!bookId) bad('缺少书籍标识');
  const slots = await progressSlots(db, bookId);
  const progress = await canonicalProgress(db, bookId, slots);
  return {
    progress: progress,
    slots: slots,
    slots_total: 3,
    server_time_ms: Date.now()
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
