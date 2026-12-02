import { fs, fileRef, uploadRef } from 'bf';

const KEY = 'vault';
const INDEX_PATH = '.brookfile/vaults.json';

function fail(message, code) {
  const err = new Error(message);
  err.code = code || 'APP_METHOD_FAILED';
  throw err;
}

function cleanPath(value) {
  const rel = String(value || '').replace(/\\/g, '/').replace(/\0/g, '').trim();
  if (!rel || rel.startsWith('/') || rel.includes('..')) fail('路径非法', 'INVALID_FILE_PATH');
  return rel;
}

function optionalPath(value) {
  const rel = String(value || '').replace(/\\/g, '/').trim();
  if (rel === '/' || rel === '') return '';
  return cleanPath(rel);
}

function baseName(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? path : path.slice(index + 1);
}

function dirName(path) {
  const index = path.lastIndexOf('/');
  return index < 0 ? '' : path.slice(0, index);
}

function exists(path) {
  try { return fs.stat(KEY, path); } catch (e) { return null; }
}

function nowText() {
  return new Date().toISOString().replace('T', ' ').slice(0, 19);
}

function makeId() {
  return 'vault-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 8);
}

function readIndex() {
  try {
    const parsed = JSON.parse(fs.read(KEY, INDEX_PATH));
    return Array.isArray(parsed.vaults) ? parsed.vaults : [];
  } catch (e) {
    return [];
  }
}

function writeIndex(vaults) {
  fs(KEY).mkdir('.brookfile');
  fs.write(KEY, INDEX_PATH, JSON.stringify({ vaults: vaults }, null, 2));
}

function joinPath(path, filename) {
  return path ? path + '/' + filename : filename;
}

function vaultItem(entry) {
  const file = joinPath(entry.path, entry.filename);
  if (!exists(file)) return null;
  return {
    id: entry.id,
    name: entry.name || entry.filename,
    description: entry.description || '',
    path: entry.path || '',
    filename: entry.filename,
    created_at: entry.created_at || nowText(),
    updated_at: entry.updated_at || nowText()
  };
}

export async function vaultList() {
  const index = readIndex();
  const vaults = [];
  const kept = [];
  for (const entry of index) {
    const item = vaultItem(entry);
    if (item) {
      vaults.push(item);
      kept.push(entry);
    }
  }
  if (kept.length !== index.length) writeIndex(kept);
  return { vaults: vaults };
}

export async function vaultCreate(payload) {
  const path = optionalPath(payload.path);
  const filename = cleanPath(payload.filename);
  if (filename.indexOf('/') >= 0) return { success: false, fail_code: 'INVALID_FILE_PATH' };
  const file = joinPath(path, filename);
  if (exists(file)) return { success: false, fail_code: 'FILE_ALREADY_EXISTS' };
  const parent = dirName(file);
  if (parent) fs(KEY).mkdir(parent);
  try {
    fs.write(KEY, file, String(payload.file_data || ''), 'base64');
  } catch (e) {
    return { success: false, fail_code: 'FILE_WRITE_ERROR' };
  }
  const id = makeId();
  const entries = readIndex();
  entries.push({ id: id, name: String(payload.name || filename), description: String(payload.description || ''), path: path, filename: filename, created_at: nowText(), updated_at: nowText() });
  writeIndex(entries);
  return { success: true, id: id };
}

export async function vaultUpdate(payload) {
  const id = String(payload.id || '');
  const entries = readIndex();
  const entry = entries.find(function (item) { return item.id === id; });
  if (!entry) return { success: false, fail_code: 'VAULT_NOT_FOUND' };
  const file = joinPath(entry.path, entry.filename);
  const parent = dirName(file);
  if (parent) fs(KEY).mkdir(parent);
  try {
    fs.write(KEY, file, String(payload.file_data || ''), 'base64');
  } catch (e) {
    return { success: false, fail_code: 'FILE_WRITE_ERROR' };
  }
  entry.updated_at = nowText();
  writeIndex(entries);
  return { success: true };
}

export async function vaultUpdateMeta(payload) {
  const id = String(payload.id || '');
  const entries = readIndex();
  const entry = entries.find(function (item) { return item.id === id; });
  if (!entry) return { success: false, fail_code: 'VAULT_NOT_FOUND' };
  if (typeof payload.name === 'string') entry.name = payload.name;
  if (typeof payload.description === 'string') entry.description = payload.description;
  entry.updated_at = nowText();
  writeIndex(entries);
  return { success: true };
}

export async function vaultDelete(payload) {
  const id = String(payload.id || '');
  const entries = readIndex();
  const entry = entries.find(function (item) { return item.id === id; });
  if (!entry) return { success: false, fail_code: 'VAULT_NOT_FOUND' };
  writeIndex(entries.filter(function (item) { return item.id !== id; }));
  return { success: true };
}

export async function vaultImport(payload) {
  const file = cleanPath(payload.file_path);
  if (!exists(file)) return { success: false, fail_code: 'FILE_NOT_FOUND' };
  const filename = baseName(file);
  const path = dirName(file);
  const entries = readIndex();
  if (entries.some(function (item) { return joinPath(item.path, item.filename) === file; })) {
    return { success: false, fail_code: 'VAULT_ALREADY_EXISTS' };
  }
  const id = makeId();
  entries.push({ id: id, name: String(payload.name || filename), description: String(payload.description || ''), path: path, filename: filename, created_at: nowText(), updated_at: nowText() });
  writeIndex(entries);
  return { success: true, id: id };
}

export async function readFile(payload) {
  const path = cleanPath(payload.path);
  if (!exists(path)) fail('文件不存在', 'FILE_NOT_FOUND');
  return fileRef(KEY, path, { name: baseName(path), mime: 'application/octet-stream' });
}

export async function prepareWrite(payload) {
  const path = cleanPath(payload.path);
  const parent = dirName(path);
  if (parent) fs(KEY).mkdir(parent);
  return uploadRef(KEY, path, { name: baseName(path), create: true });
}

export async function browse(payload) {
  const rel = optionalPath(payload.path);
  const items = fs.list(KEY, rel);
  return {
    files: items.map(function (item) {
      return {
        name: item.name,
        file_type: item.type === 'dir' ? 'directory' : 'file',
        size: Number(item.size || 0) || 0,
        modified: item.mtime || ''
      };
    })
  };
}
