import { fs, http, process, dirs, push } from 'bf';

const DATA_KEY = 'data';
const DOWNLOAD_KEY = 'download';
const SETTINGS_PATH = 'settings.json';
const TRACKER_LIMIT = 50;
const RPC_KEYS = [
  'gid', 'status', 'totalLength', 'completedLength', 'downloadSpeed', 'uploadSpeed',
  'uploadLength', 'seeder', 'connections', 'numSeeders', 'errorCode', 'errorMessage', 'files', 'bittorrent', 'dir',
  'followedBy', 'following', 'belongsTo'
];

function notifyDownloadsChanged() {
  try {
    push.send({ type: 'downloads.changed' });
  } catch (error) {}
}

function fail(message, code) {
  const error = new Error(message);
  error.code = code || 'APP_METHOD_FAILED';
  throw error;
}

function defaultSettings() {
  return { daemon: null, trackers: [], uploadLimit: 0, seedRatio: 1 };
}

function normalizeUploadLimit(value) {
  const bytes = Number(value);
  if (!Number.isFinite(bytes) || bytes < 0) fail('上传上限必须是非负数字', 'PARAM_INVALID');
  if (bytes > 1024 * 1024 * 1024) fail('上传上限过大', 'PARAM_INVALID');
  return Math.round(bytes);
}

function normalizeSeedRatio(value) {
  const ratio = Number(value);
  if (!Number.isFinite(ratio) || ratio < 0) fail('分享率必须是非负数字', 'PARAM_INVALID');
  if (ratio > 100) fail('分享率过大', 'PARAM_INVALID');
  return Math.round(ratio * 10) / 10;
}

function readSettings() {
  let parsed = null;
  try {
    parsed = JSON.parse(fs.read(DATA_KEY, SETTINGS_PATH));
  } catch (error) {
    return defaultSettings();
  }
  if (!parsed || typeof parsed !== 'object') return defaultSettings();
  const daemon = parsed.daemon && parsed.daemon.port && parsed.daemon.secret ? parsed.daemon : null;
  const trackers = Array.isArray(parsed.trackers)
    ? parsed.trackers.map((item) => String(item || '').trim()).filter(Boolean)
    : [];
  let uploadLimit = 0;
  try {
    uploadLimit = normalizeUploadLimit(parsed.uploadLimit || 0);
  } catch (error) {
    uploadLimit = 0;
  }
  let seedRatio = 1;
  try {
    seedRatio = normalizeSeedRatio(parsed.seedRatio === undefined ? 1 : parsed.seedRatio);
  } catch (error) {
    seedRatio = 1;
  }
  return { daemon, trackers, uploadLimit, seedRatio };
}

function saveSettings(settings) {
  try { fs(DATA_KEY).mkdir(''); } catch (error) {}
  fs.write(DATA_KEY, SETTINGS_PATH, JSON.stringify({
    daemon: settings.daemon || null,
    trackers: Array.isArray(settings.trackers) ? settings.trackers : [],
    uploadLimit: Math.max(0, Number(settings.uploadLimit) || 0),
    seedRatio: Math.max(0, Number(settings.seedRatio === undefined ? 1 : settings.seedRatio) || 0)
  }, null, 2));
}

function readDaemonConfig(settings) {
  return settings && settings.daemon ? settings.daemon : null;
}

function saveDaemonConfig(settings, config) {
  settings.daemon = config;
  saveSettings(settings);
}

function readTrackers(settings) {
  return settings && Array.isArray(settings.trackers) ? settings.trackers : [];
}

function normalizeTrackers(input) {
  const raw = Array.isArray(input.trackers)
    ? input.trackers
    : String((input && input.trackers) || '').split(/[\r\n,]+/);
  const trackers = [];
  raw.forEach((item) => {
    const text = String(item || '').trim();
    if (!text) return;
    if (text.length > 2048) fail('单个 tracker 地址过长', 'PARAM_INVALID');
    if (!/^(udp|http|https):\/\/[^\s]+$/i.test(text)) {
      fail('tracker 必须是 udp://、http:// 或 https:// 地址', 'PARAM_INVALID');
    }
    if (trackers.indexOf(text) < 0) trackers.push(text);
  });
  if (trackers.length > TRACKER_LIMIT) fail(`最多配置 ${TRACKER_LIMIT} 个 tracker`, 'PARAM_INVALID');
  return trackers;
}

async function applyTrackers(config, trackers) {
  await rpcWith(config, 'aria2.changeGlobalOption', [{ 'bt-tracker': (trackers || []).join(',') }], 0);
}

async function applyGlobalSettings(config, trackers, uploadLimit, seedRatio) {
  const ratio = Math.max(0, Number(seedRatio) || 0);
  const options = {
    'bt-tracker': (trackers || []).join(','),
    'max-overall-upload-limit': String(Math.max(0, Number(uploadLimit) || 0))
  };
  if (ratio > 0) {
    options['seed-ratio'] = String(ratio);
    options['seed-time'] = '525600';
  } else {
    options['seed-time'] = '0';
  }
  await rpcWith(config, 'aria2.changeGlobalOption', [options], 0);
}

function magnetHasTracker(urls) {
  return (urls || []).some((item) => /[?&]tr=/i.test(String(item || '')));
}

function magnetTrackerCount(urls) {
  let count = 0;
  (urls || []).forEach((item) => {
    const matches = String(item || '').match(/[?&]tr=/gi);
    if (matches) count += matches.length;
  });
  return count;
}

function randomSecret() {
  const alphabet = 'abcdefghijklmnopqrstuvwxyz0123456789';
  let out = '';
  for (let i = 0; i < 32; i += 1) out += alphabet[Math.floor(Math.random() * alphabet.length)];
  return out;
}

function joinPath(base, name) {
  const sep = base.includes('\\') ? '\\' : '/';
  return String(base).replace(/[\\/]+$/, '') + sep + name;
}

function normalizePath(value) {
  return String(value || '').replace(/\\/g, '/');
}

function baseName(value) {
  const parts = normalizePath(value).split('/').filter(Boolean);
  return parts.length ? parts[parts.length - 1] : '';
}

function fileExists(key, path) {
  try {
    fs.stat(key, path);
    return true;
  } catch (error) {
    return false;
  }
}

function buildDaemonArgs(dataDir, downloadDir, port, secret, settings) {
  const session = joinPath(dataDir, 'aria2.session');
  const logFile = joinPath(dataDir, 'aria2.log');
  const dhtFile = joinPath(dataDir, 'dht.dat');
  const dhtFile6 = joinPath(dataDir, 'dht6.dat');
  const uploadLimit = Math.max(0, Number(settings && settings.uploadLimit) || 0);
  const args = [
    '--enable-rpc=true',
    '--rpc-listen-all=false',
    `--rpc-listen-port=${port}`,
    `--rpc-secret=${secret}`,
    `--dir=${downloadDir}`,
    '--continue=true',
    '--auto-file-renaming=true',
    '--file-allocation=none',
    `--max-overall-upload-limit=${uploadLimit}`,
    `--save-session=${session}`,
    '--save-session-interval=30',
    '--force-save=true',
    `--log=${logFile}`,
    '--log-level=warn',
    '--console-log-level=warn',
    '--enable-dht=true',
    '--enable-dht6=false',
    '--enable-peer-exchange=true',
    '--bt-enable-lpd=true',
    '--dht-entry-point=dht.transmissionbt.com:6881',
    `--dht-file-path=${dhtFile}`,
    `--dht-file-path6=${dhtFile6}`,
    '--bt-tracker-connect-timeout=15',
    '--bt-tracker-timeout=15',
    '--bt-save-metadata=true',
    '--follow-torrent=true',
    '--max-concurrent-downloads=5',
    '--max-download-result=1000'
  ];
  const seedRatio = Math.max(0, Number(settings && settings.seedRatio === undefined ? 1 : settings.seedRatio) || 0);
  if (seedRatio > 0) args.push(`--seed-ratio=${seedRatio}`);
  else args.push('--seed-time=0');
  if (fileExists(DATA_KEY, 'aria2.session')) args.push(`--input-file=${session}`);
  return args;
}

function aria2FailureText(message) {
  const text = String(message || '').trim();
  const lower = text.toLowerCase();
  if (/no uri to download/.test(lower)) return '下载地址无效或无法识别，请检查后重试';
  if (/unrecognized uri|unsupported protocol/.test(lower)) return '下载地址协议不受支持，请使用 http、https、ftp、磁力链或种子文件';
  if (/invalid torrent|bencode|torrent file/.test(lower)) return '种子文件无法识别或已损坏';
  if (/resource not found/.test(lower)) return '下载资源不存在或已被删除';
  if (/not found/.test(lower)) return '任务不存在或已被删除';
  if (/not enough disk space/.test(lower)) return '磁盘空间不足，无法开始下载';
  if (/unauthorized|token/.test(lower)) return '下载服务鉴权失败，请重启下载服务';
  if (/cannot open|failed to open/.test(lower)) return '无法写入下载目录，请检查目录权限';
  return text || '下载服务调用失败';
}

async function rpcWith(config, method, params, retries) {
  if (!config || !config.port || !config.secret) fail('下载服务尚未初始化', 'DAEMON_NOT_READY');
  const body = JSON.stringify({
    jsonrpc: '2.0',
    id: 'brookfile',
    method,
    params: [`token:${config.secret}`].concat(params || [])
  });
  const response = await http.request({
    url: `http://127.0.0.1:${config.port}/jsonrpc`,
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body,
    retries: retries === undefined ? 0 : retries,
    retryDelayMs: 150
  });
  if (!response || (response.status !== 200 && response.status !== 400)) {
    fail(`aria2 RPC 返回 HTTP ${response ? response.status : '未知'}`, 'ARIA2_HTTP');
  }
  let payload;
  try {
    payload = JSON.parse(response.body || '{}');
  } catch (error) {
    fail('aria2 RPC 返回无法解析', 'ARIA2_PROTOCOL');
  }
  if (payload.error) {
    const raw = payload.error.message || '';
    const text = aria2FailureText(raw);
    const error = new Error(text);
    error.aria2Message = raw;
    const lower = raw.toLowerCase();
    if (method === 'aria2.addUri' && /no uri to download|unrecognized uri|unsupported protocol/.test(lower)) {
      error.code = 'URL_INVALID';
    } else if (method === 'aria2.addTorrent' && /bencode|torrent/.test(lower)) {
      error.code = 'TORRENT_INVALID';
    } else {
      error.code = 'ARIA2_ERROR';
    }
    throw error;
  }
  return payload.result;
}

async function ensureDaemon(settings) {
  const existing = readDaemonConfig(settings);
  if (existing) {
    try {
      const version = await rpcWith(existing, 'aria2.getVersion', [], 1);
      const current = version && version.version ? version.version : existing.version || '';
      if (current !== existing.version) {
        existing.version = current;
        saveDaemonConfig(settings, existing);
      }
      return existing;
    } catch (error) {
      // 旧进程已退出或端口被占用，重新选择一个端口启动。
      settings.daemon = null;
    }
  }

  let dataDir;
  let downloadDir;
  try {
    dataDir = dirs.path(DATA_KEY);
    downloadDir = dirs.path(DOWNLOAD_KEY);
  } catch (error) {
    fail('应用目录未配置完整，请先在设置中绑定数据目录和下载保存目录', 'DIR_NOT_READY');
  }

  const secret = randomSecret();
  let lastError = null;
  for (let i = 0; i < 10; i += 1) {
    const port = 20000 + Math.floor(Math.random() * 40000);
    const trial = { port, secret, version: '' };
    let handle = null;
    try {
      handle = process.start('aria2', buildDaemonArgs(dataDir, downloadDir, port, secret, settings), {
        cwd: dataDir,
        capture: false,
        stdin: false
      });
      trial.handle = handle.id;
      trial.pid = handle.pid;
      const version = await rpcWith(trial, 'aria2.getVersion', [], 12);
      trial.version = version && version.version ? version.version : '';
      saveDaemonConfig(settings, trial);
      const trackers = readTrackers(settings);
      if (trackers.length) {
        try { await applyTrackers(trial, trackers); } catch (error) {}
      }
      return trial;
    } catch (error) {
      lastError = error;
      if (handle && handle.id) {
        try { process.stop(handle.id); } catch (ignored) {}
      }
    }
  }
  fail(lastError && lastError.message ? lastError.message : 'aria2 启动失败', 'DAEMON_START_FAILED');
}

async function fetchAriaTasks(config) {
  const active = await rpcWith(config, 'aria2.tellActive', [RPC_KEYS], 0);
  const waiting = await rpcWith(config, 'aria2.tellWaiting', [0, 1000, RPC_KEYS], 0);
  const stopped = await rpcWith(config, 'aria2.tellStopped', [0, 1000, RPC_KEYS], 0);
  return [].concat(active || [], waiting || [], stopped || []);
}

function fileInfo(task) {
  const files = Array.isArray(task.files) ? task.files : [];
  const first = files.length ? files[0] : null;
  return first || {};
}

function relativeDownloadPath(absolutePath) {
  if (!absolutePath) return '';
  const root = normalizePath(dirs.path(DOWNLOAD_KEY));
  const target = normalizePath(absolutePath);
  if (target === root) return '';
  if (target.indexOf(root + '/') === 0) return target.slice(root.length + 1);
  return '';
}

function taskFileList(task) {
  return Array.isArray(task && task.files) ? task.files : [];
}

function fileSelected(file) {
  return !file || file.selected === undefined || String(file.selected) !== 'false';
}

function taskFileStats(task) {
  const files = taskFileList(task);
  let selectedCount = 0;
  let selectedLength = 0;
  let totalLength = 0;
  files.forEach((file) => {
    const length = Number((file && file.length) || 0);
    totalLength += length;
    if (fileSelected(file)) {
      selectedCount += 1;
      selectedLength += length;
    }
  });
  return {
    files,
    fileCount: files.length,
    selectedCount,
    selectedLength,
    totalLength
  };
}

function isMetadataTask(task) {
  return taskFileList(task).some((file) => String((file && file.path) || '').indexOf('[METADATA]') >= 0);
}

async function tellTask(config, gid) {
  return await rpcWith(config, 'aria2.tellStatus', [gid, RPC_KEYS], 0);
}

async function resolveTask(config, gid) {
  let task = await tellTask(config, gid);
  let parent = null;
  if (Array.isArray(task.followedBy) && task.followedBy.length) {
    parent = task;
    task = await tellTask(config, String(task.followedBy[0]));
  } else if (task.following) {
    try {
      parent = await tellTask(config, String(task.following));
    } catch (error) {
      parent = null;
    }
  }
  return { task, parent, requestedGid: String(gid) };
}

function isTaskGone(error) {
  if (!error || error.code !== 'ARIA2_ERROR') return false;
  return /not found/i.test(String(error.aria2Message || error.message || ''));
}

function removedTaskFiles(gid, input) {
  const rawOffset = Number(input.offset || 0);
  const rawLimit = Number(input.limit || 500);
  const offset = Number.isFinite(rawOffset) && rawOffset > 0 ? Math.floor(rawOffset) : 0;
  const limit = Number.isFinite(rawLimit) ? Math.min(2000, Math.max(1, Math.floor(rawLimit))) : 500;
  return {
    gid: String(gid),
    parentGid: '',
    name: '任务',
    phase: 'removed',
    ready: false,
    metadata: false,
    status: 'removed',
    totalLength: 0,
    selectedLength: 0,
    completedLength: 0,
    fileCount: 0,
    selectedCount: 0,
    selectionRequired: false,
    selectionLocked: true,
    hasSelection: false,
    canStart: false,
    files: [],
    offset,
    limit,
    hasMore: false,
    errorCode: '',
    errorMessage: ''
  };
}

async function getTaskOption(config, gid) {
  try {
    return await rpcWith(config, 'aria2.getOption', [gid], 0) || {};
  } catch (error) {
    return {};
  }
}

function normalizeIndexes(input, fileCount) {
  let raw = [];
  if (input && input.all) {
    for (let index = 1; index <= fileCount; index += 1) raw.push(index);
  } else if (input && Array.isArray(input.indexes)) {
    raw = input.indexes;
  } else if (input && input.indexes !== undefined && input.indexes !== null) {
    raw = String(input.indexes).split(',');
  }
  const indexes = [];
  raw.forEach((value) => {
    const index = Number(value);
    if (!Number.isFinite(index) || Math.floor(index) !== index || index < 1 || index > fileCount) {
      fail(`文件序号必须在 1-${fileCount} 之间`, 'PARAM_INVALID');
    }
    if (indexes.indexOf(index) < 0) indexes.push(index);
  });
  indexes.sort((left, right) => left - right);
  if (indexes.length > 5000) fail('一次最多选择 5000 个文件', 'PARAM_INVALID');
  return indexes;
}

function indexSpec(indexes) {
  const parts = [];
  let start = null;
  let previous = null;
  indexes.forEach((index) => {
    if (start === null) {
      start = index;
      previous = index;
      return;
    }
    if (index === previous + 1) {
      previous = index;
      return;
    }
    parts.push(start === previous ? String(start) : `${start}-${previous}`);
    start = index;
    previous = index;
  });
  if (start !== null) parts.push(start === previous ? String(start) : `${start}-${previous}`);
  return parts.join(',');
}

function announceCount(bittorrent) {
  let count = 0;
  const groups = bittorrent && Array.isArray(bittorrent.announceList) ? bittorrent.announceList : [];
  groups.forEach((group) => {
    if (Array.isArray(group)) count += group.length;
    else if (group) count += 1;
  });
  return count;
}

function friendlyTaskError(code, message) {
  const value = String(code || '');
  const text = String(message || '').trim();
  if (value === '13' || /exists, but a control file/i.test(text)) {
    return '下载目录中已存在同名文件，且没有断点续传记录；请删除该文件后重试';
  }
  if (value === '3' || /resource not found/i.test(text)) return '下载资源不存在或已失效';
  if (value === '9' || /not enough disk space/i.test(text)) return '磁盘空间不足，无法完成下载';
  if (value === '1') return '下载请求被拒绝，请检查下载地址或权限';
  if (text) return text;
  return value ? `下载失败（aria2 错误 ${value}）` : '';
}

function pathMeta(relative) {
  try {
    return fs.stat(DOWNLOAD_KEY, relative);
  } catch (error) {
    return null;
  }
}

function collectTree(relative, entries, depth) {
  let items;
  try {
    items = fs.list(DOWNLOAD_KEY, relative) || [];
  } catch (error) {
    return;
  }
  items.forEach((item) => {
    if (item.type === 'dir') {
      if (depth < 4) collectTree(item.path, entries, depth + 1);
      entries.push({ path: item.path, type: 'dir', size: 0 });
    } else {
      entries.push({ path: item.path, type: 'file', size: Number(item.size || 0) });
    }
  });
}

function clearEmptyPlaceholders(task, targetFiles) {
  const files = (targetFiles || []).filter((file) => file && file.path);
  const rels = files.map((file) => relativeDownloadPath(file.path || '')).filter(Boolean);
  if (!rels.length) return { cleaned: 0, conflict: false };
  const controls = [rels[0].split('/')[0] + '.aria2'].concat(rels.map((rel) => rel + '.aria2'));
  if (controls.some((rel) => pathMeta(rel))) return { cleaned: 0, conflict: false };

  const multi = rels.length > 1 || rels[0].indexOf('/') >= 0;
  const rootRel = multi ? rels[0].split('/')[0] : rels[0];
  const root = pathMeta(rootRel);
  if (!root) return { cleaned: 0, conflict: false };

  if (!multi) {
    if (root.type !== 'file') return { cleaned: 0, conflict: false };
    if (Number(root.size || 0) > 0) return { cleaned: 0, conflict: true };
    try { fs.remove(DOWNLOAD_KEY, rootRel); } catch (error) { return { cleaned: 0, conflict: true }; }
    return { cleaned: 1, conflict: false };
  }

  if (root.type !== 'dir') return { cleaned: 0, conflict: true };
  const entries = [];
  collectTree(rootRel, entries, 0);
  const actualFiles = entries.filter((entry) => entry.type === 'file');
  if (actualFiles.some((entry) => entry.size > 0)) return { cleaned: 0, conflict: true };
  if (!actualFiles.length) return { cleaned: 0, conflict: false };

  let cleaned = 0;
  actualFiles.forEach((entry) => {
    try {
      fs.remove(DOWNLOAD_KEY, entry.path);
      cleaned += 1;
    } catch (error) {}
  });
  entries.filter((entry) => entry.type === 'dir').forEach((entry) => {
    try { fs.remove(DOWNLOAD_KEY, entry.path); } catch (error) {}
  });
  try { fs.remove(DOWNLOAD_KEY, rootRel); } catch (error) {}
  return { cleaned, conflict: false };
}

function rowFromAria(task, settings) {
  const stats = taskFileStats(task);
  const files = stats.files;
  const file = files.length ? files[0] : {};
  const path = String(file.path || '');
  const bittorrent = task.bittorrent && typeof task.bittorrent === 'object' ? task.bittorrent : {};
  const info = bittorrent.info && typeof bittorrent.info === 'object' ? bittorrent.info : null;
  const metadata = path.indexOf('[METADATA]') >= 0;
  const metadataReady = Boolean(info);
  const torrentName = (info && info.name) ? String(info.name) : '';
  const selectedFiles = files.filter(fileSelected);
  const multiple = stats.fileCount > 1;
  let filename = '';
  if (metadata) {
    filename = torrentName || '磁力链任务';
  } else if (multiple) {
    if (selectedFiles.length === 1) filename = baseName(selectedFiles[0].path) || torrentName || '任务';
    else filename = torrentName || (stats.selectedCount ? `${stats.selectedCount} 个文件` : '任务');
  } else {
    filename = baseName(path) || torrentName || '任务';
  }
  const urls = [];
  (Array.isArray(file.uris) ? file.uris : []).forEach((item) => {
    if (item && item.uri && urls.indexOf(String(item.uri)) < 0) urls.push(String(item.uri));
  });
  const followedBy = Array.isArray(task.followedBy) ? task.followedBy.map(String) : [];
  const announce = announceCount(bittorrent);
  const magnetTrackers = magnetTrackerCount(urls);
  const configuredTrackers = metadata ? readTrackers(settings).length : 0;
  const trackerCount = announce || magnetTrackers || configuredTrackers;
  const total = Number(task.totalLength || 0);
  const completed = Number(task.completedLength || 0);
  const visibleFileCount = metadata && !metadataReady ? 0 : stats.fileCount;
  let progress = 0;
  if (task.status === 'complete') progress = 100;
  else if (total > 0) progress = Math.round((completed / total) * 1000) / 10;
  let warning = '';
  if (metadata && !metadataReady && ['active', 'waiting', 'paused'].indexOf(String(task.status || '')) >= 0
      && trackerCount === 0) {
    warning = '无 Tracker';
  }
  let phase = String(task.status || 'unknown');
  if (metadata && !metadataReady) phase = 'metadata';
  else if (metadata && metadataReady && followedBy.length) phase = 'metadata-ready';
  const selectedPath = metadata ? '' : (selectedFiles.length === 1 ? relativeDownloadPath(selectedFiles[0].path) : '');
  return {
    gid: String(task.gid || ''),
    status: String(task.status || 'unknown'),
    phase,
    filename: filename || String(task.gid || '任务'),
    dir: String(task.dir || ''),
    filePath: selectedPath,
    totalLength: total,
    fileLength: visibleFileCount ? stats.totalLength : 0,
    completedLength: completed,
    progress,
    downloadSpeed: Number(task.downloadSpeed || 0),
    uploadSpeed: Number(task.uploadSpeed || 0),
    uploadLength: Number(task.uploadLength || 0),
    seeding: task.status === 'active' && String(task.seeder || '') === 'true',
    shareRatio: completed > 0 ? Math.round((Number(task.uploadLength || 0) / completed) * 100) / 100 : 0,
    seedRatio: Math.max(0, Number(settings && settings.seedRatio === undefined ? 1 : settings.seedRatio) || 0),
    connections: Number(task.connections || 0),
    numSeeders: Number(task.numSeeders || 0),
    announceCount: announce,
    trackerCount,
    metadata,
    metadataReady,
    metadataHidden: followedBy.length > 0,
    followedBy,
    following: String(task.following || ''),
    fileCount: visibleFileCount,
    selectedCount: visibleFileCount ? stats.selectedCount : 0,
    selectedLength: visibleFileCount ? stats.selectedLength : 0,
    multiple: visibleFileCount > 1,
    selectionRequired: false,
    selectionLocked: task.status === 'active' || task.status === 'complete' || completed > 0,
    hasSelection: false,
    torrentName,
    warning,
    errorCode: String(task.errorCode || ''),
    errorMessage: friendlyTaskError(task.errorCode, task.errorMessage),
    urls,
    canPause: task.status === 'active' || task.status === 'waiting',
    canResume: task.status === 'paused',
    canCancel: task.status === 'active' || task.status === 'waiting',
    canDelete: true,
    fileKey: DOWNLOAD_KEY
  };
}

async function decorateTaskRows(config, rows) {
  for (let index = 0; index < rows.length; index += 1) {
    const row = rows[index];
    if (!row || row.metadata || row.status !== 'paused') continue;
    if (row.fileCount <= 1 || Number(row.completedLength || 0) > 0) continue;
    const option = await getTaskOption(config, row.gid);
    const hasSelection = Boolean(option && option['select-file']);
    row.hasSelection = hasSelection;
    row.selectionRequired = !hasSelection;
    row.phase = row.selectionRequired ? 'selection' : 'paused';
    row.canResume = !row.selectionRequired;
    if (row.selectionRequired) {
      row.selectedCount = 0;
      row.selectedLength = 0;
    }
  }
}

function parseUrls(input) {
  const raw = Array.isArray(input.urls) ? input.urls : (input.url ? [input.url] : []);
  const urls = [];
  raw.forEach((value) => {
    const url = String(value || '').trim();
    if (url && !url.includes('\0')) urls.push(url);
  });
  if (!urls.length) fail('url 或 urls 必填', 'PARAM_INVALID');
  if (urls.length > 32) fail('一次最多 32 个 URL', 'PARAM_INVALID');
  urls.forEach((url) => {
    if (!/^(magnet:|https?:\/\/|ftps?:\/\/)/i.test(url)) {
      const brief = url.length > 60 ? `${url.slice(0, 60)}…` : url;
      fail(`下载地址无效：${brief}，请使用 http、https、ftp 链接或磁力链`, 'URL_INVALID');
    }
  });
  return urls;
}

function safeFilename(value) {
  const name = String(value || '').trim();
  if (!name) return '';
  if (name === '.' || name === '..' || /[\\/\0]/.test(name)) {
    fail('filename 只能是文件名，不能包含路径', 'PARAM_INVALID');
  }
  return name;
}

function buildAddOptions(input) {
  const options = {};
  const filename = safeFilename(input.filename);
  if (filename) options.out = filename;

  if (input.headers && typeof input.headers === 'object') {
    const header = [];
    Object.keys(input.headers).forEach((name) => {
      const value = input.headers[name];
      if (value === undefined || value === null) return;
      const key = String(name).trim();
      const text = String(value);
      if (!key || /[\r\n\0]/.test(key) || /[\r\n\0]/.test(text)) {
        fail('headers 含非法字符', 'PARAM_INVALID');
      }
      header.push(`${key}: ${text}`);
    });
    if (header.length) options.header = header;
  }

  const mapped = [
    ['proxy', 'all-proxy'],
    ['max_download_limit', 'max-download-limit'],
    ['split', 'split'],
    ['max_connection_per_server', 'max-connection-per-server'],
    ['http_user', 'http-user'],
    ['http_password', 'http-passwd'],
    ['ftp_user', 'ftp-user'],
    ['ftp_password', 'ftp-passwd'],
    ['checksum', 'checksum']
  ];
  mapped.forEach(([source, target]) => {
    if (input[source] !== undefined && input[source] !== null && input[source] !== '') {
      options[target] = String(input[source]);
    }
  });

  if (input.options && typeof input.options === 'object') {
    Object.keys(input.options).forEach((name) => {
      const key = String(name).trim();
      const value = input.options[name];
      if (!key || value === undefined || value === null) return;
      if (key === 'dir') fail('不支持在任务里修改下载目录', 'PARAM_INVALID');
      if (['pause', 'pause-metadata', 'select-file', 'bt-remove-unselected-file'].indexOf(key) >= 0) {
        fail(`${key} 只能由应用启动流程设置`, 'PARAM_INVALID');
      }
      if (key === 'out') {
        const out = safeFilename(value);
        if (out) options.out = out;
        return;
      }
      if (key === 'header') {
        const list = Array.isArray(value) ? value : [value];
        const current = Array.isArray(options.header) ? options.header : [];
        list.forEach((item) => {
          const text = String(item);
          if (/[\r\n\0]/.test(text)) fail('header 含非法字符', 'PARAM_INVALID');
          current.push(text);
        });
        options.header = current;
        return;
      }
      options[key] = typeof value === 'boolean' ? (value ? 'true' : 'false') : String(value);
    });
  }

  return options;
}

async function taskList(input) {
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  const filter = input || {};
  if (filter.range && filter.range !== 'all') {
    fail('任务列表不再按时间筛选，任务状态以 aria2 为准', 'PARAM_INVALID');
  }

  const tasks = (await fetchAriaTasks(config))
    .map((task) => rowFromAria(task, settings))
    .filter((task) => !task.metadataHidden)
    .filter((task) => !(task.phase === 'metadata'
      && ['active', 'waiting', 'paused'].indexOf(String(task.status || '')) >= 0));

  const visibleNumActive = tasks.filter((task) => task.status === 'active').length;
  const visibleNumWaiting = tasks.filter((task) => task.status === 'waiting').length;
  const visibleNumStopped = tasks.length - visibleNumActive - visibleNumWaiting;

  let items = tasks;
  if (filter.status && filter.status !== 'all') {
    const status = String(filter.status);
    items = items.filter((task) => task.status === status);
  }
  const keyword = String(filter.query || '').trim();
  if (keyword) {
    if (keyword.length > 200) fail('query 过长', 'PARAM_INVALID');
    const lowered = keyword.toLowerCase();
    items = items.filter((task) => {
      if (String(task.filename || '').toLowerCase().indexOf(lowered) >= 0) return true;
      return (task.urls || []).some((url) => String(url || '').toLowerCase().indexOf(lowered) >= 0);
    });
  }

  const total = items.length;
  const rawOffset = Number(filter.offset || 0);
  const rawLimit = Number(filter.limit || 200);
  const offset = Number.isFinite(rawOffset) && rawOffset > 0 ? Math.floor(rawOffset) : 0;
  const limit = Number.isFinite(rawLimit) ? Math.min(200, Math.max(1, Math.floor(rawLimit))) : 200;
  const page = items.slice(offset, offset + limit);
  await decorateTaskRows(config, page);

  const global = await rpcWith(config, 'aria2.getGlobalStat', [], 0).catch(() => ({}));
  return {
    daemon: {
      running: true,
      version: config.version || '',
      downloadSpeed: Number(global.downloadSpeed || 0),
      uploadSpeed: Number(global.uploadSpeed || 0),
      numActive: visibleNumActive,
      numWaiting: visibleNumWaiting,
      numStopped: visibleNumStopped
    },
    items: page,
    total,
    offset,
    limit,
    hasMore: offset + page.length < total
  };
}

function detectTaskKind(urls) {
  if (urls.some((item) => /^magnet:/i.test(item))) return 'magnet';
  if (urls.some((item) => /\.torrent(?:[?#].*)?$/i.test(item))) return 'torrent';
  return 'direct';
}

async function taskAdd(input) {
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  const urls = parseUrls(input || {});
  const options = buildAddOptions(input || {});
  const kind = detectTaskKind(urls);
  const magnet = kind === 'magnet';
  let warning = '';
  if (magnet) {
    const explicit = options['bt-tracker'];
    if (!explicit && !magnetHasTracker(urls)) {
      const configured = readTrackers(settings);
      if (configured.length) {
        options['bt-tracker'] = configured.join(',');
      } else {
        warning = '无 Tracker';
      }
    }
  }
  delete options.pause;
  delete options['pause-metadata'];
  if (kind === 'direct') {
    options.pause = 'true';
    options['pause-metadata'] = 'true';
  } else {
    options['pause-metadata'] = 'true';
  }
  const gid = await rpcWith(config, 'aria2.addUri', [urls, options], 0);
  notifyDownloadsChanged();
  return {
    gid: String(gid),
    warning,
    kind,
    requiresStart: true,
    mayRequireSelection: kind !== 'direct'
  };
}

const TORRENT_MAX_BYTES = 2 * 1024 * 1024;

function parseTorrentBase64(input) {
  let text = String((input && (input.torrent || input.content || input.base64)) || '').trim();
  if (!text) fail('种子文件内容不能为空', 'PARAM_INVALID');
  if (/^data:/i.test(text)) {
    const comma = text.indexOf(',');
    if (comma < 0) fail('种子文件内容不是有效的 base64', 'TORRENT_INVALID');
    text = text.slice(comma + 1);
  }
  text = text.replace(/\s+/g, '');
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(text) || text.length % 4 !== 0) {
    fail('种子文件内容不是有效的 base64', 'TORRENT_INVALID');
  }
  const padding = text.endsWith('==') ? 2 : (text.endsWith('=') ? 1 : 0);
  const bytes = Math.floor(text.length / 4) * 3 - padding;
  if (bytes < 64) fail('种子文件内容过小，可能不是有效的种子文件', 'TORRENT_INVALID');
  if (bytes > TORRENT_MAX_BYTES) fail('种子文件不能超过 2 MB', 'TORRENT_TOO_LARGE');
  return { text, bytes };
}

async function taskAddTorrent(input) {
  input = input || {};
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  const torrent = parseTorrentBase64(input);
  const options = buildAddOptions(input);
  delete options.out;
  delete options.pause;
  delete options['pause-metadata'];
  options.pause = 'true';
  const gid = await rpcWith(config, 'aria2.addTorrent', [torrent.text, [], options], 0);
  notifyDownloadsChanged();
  return {
    gid: String(gid),
    warning: '',
    kind: 'torrent',
    requiresStart: true,
    mayRequireSelection: true,
    name: safeFilename(input.name),
    size: torrent.bytes
  };
}

async function taskFiles(input) {
  input = input || {};
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  let resolved;
  try {
    resolved = await resolveTask(config, gid);
  } catch (error) {
    if (isTaskGone(error)) return removedTaskFiles(gid, input);
    fail('任务不存在或文件列表尚未生成', 'NOT_FOUND');
  }
  const task = resolved.task;
  const parent = resolved.parent;
  const stats = taskFileStats(task);
  const metadata = isMetadataTask(task);
  const bittorrent = task.bittorrent && typeof task.bittorrent === 'object' ? task.bittorrent : {};
  const info = bittorrent.info && typeof bittorrent.info === 'object' ? bittorrent.info : null;
  const torrentName = info && info.name ? String(info.name) : '';
  const ready = stats.fileCount > 0 && !metadata;
  const rawOffset = Number(input.offset || 0);
  const rawLimit = Number(input.limit || 500);
  const offset = Number.isFinite(rawOffset) && rawOffset > 0 ? Math.floor(rawOffset) : 0;
  const limit = Number.isFinite(rawLimit) ? Math.min(2000, Math.max(1, Math.floor(rawLimit))) : 500;
  const files = (ready ? stats.files.slice(offset, offset + limit) : []).map((file) => ({
    index: Number(file.index || 0),
    path: relativeDownloadPath(file.path || ''),
    name: baseName(file.path || '') || String(file.index || ''),
    length: Number(file.length || 0),
    selected: fileSelected(file),
    completedLength: Number(file.completedLength || 0)
  }));
  const selectionLocked = task.status === 'active' || task.status === 'complete'
    || Number(task.completedLength || 0) > 0;
  let hasSelection = false;
  let selectionRequired = false;
  if (ready && task.status === 'paused' && stats.fileCount > 1 && !selectionLocked) {
    const option = await getTaskOption(config, task.gid);
    hasSelection = Boolean(option && option['select-file']);
    selectionRequired = !hasSelection;
  }
  let phase = String(task.status || 'unknown');
  if (!ready && metadata) phase = 'metadata';
  else if (phase === 'paused' && selectionRequired) phase = 'selection';
  let name = torrentName;
  if (!name && ready && stats.files.length) name = baseName(stats.files[0].path || '');
  return {
    gid: String(task.gid || gid),
    parentGid: parent ? String(parent.gid || '') : '',
    name: name || '任务',
    phase,
    ready,
    metadata,
    status: String(task.status || 'unknown'),
    totalLength: ready ? stats.totalLength : 0,
    selectedLength: ready && !selectionRequired ? stats.selectedLength : 0,
    completedLength: Number(task.completedLength || 0),
    fileCount: ready ? stats.fileCount : 0,
    selectedCount: ready && !selectionRequired ? stats.selectedCount : 0,
    selectionRequired,
    selectionLocked,
    hasSelection,
    canStart: ready && task.status === 'paused',
    files,
    offset,
    limit,
    hasMore: offset + files.length < (ready ? stats.fileCount : 0),
    errorCode: String(task.errorCode || ''),
    errorMessage: friendlyTaskError(task.errorCode, task.errorMessage)
  };
}

async function taskStart(input) {
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  let resolved;
  try {
    resolved = await resolveTask(config, gid);
  } catch (error) {
    fail('任务不存在', 'NOT_FOUND');
  }
  const task = resolved.task;
  const stats = taskFileStats(task);
  if (!stats.fileCount || isMetadataTask(task)) {
    fail('种子信息还没有解析完成', 'TASK_NOT_READY');
  }
  const status = String(task.status || '');
  const requestedIndexes = normalizeIndexes(input || {}, stats.fileCount);
  const started = Number(task.completedLength || 0) > 0;
  if (status === 'active' || status === 'complete') {
    if (requestedIndexes.length) fail('任务已经开始，不能再修改文件选择', 'TASK_ALREADY_STARTED');
    return { ok: true, gid: String(task.gid || gid), status, alreadyStarted: true };
  }
  if (status === 'error' || status === 'removed') {
    fail('任务当前状态不能启动', 'TASK_NOT_READY');
  }
  if (started && requestedIndexes.length) {
    fail('任务已经开始，不能再修改文件选择', 'TASK_ALREADY_STARTED');
  }
  const option = await getTaskOption(config, task.gid);
  const hasSelection = Boolean(option && option['select-file']);
  if (status === 'paused' && stats.fileCount > 1 && !hasSelection && !requestedIndexes.length && !started) {
    fail('这是多文件任务，请先选择要下载的文件', 'NEED_SELECTION');
  }
  let selectedCount = stats.selectedCount;
  let selectedLength = stats.selectedLength;
  if (requestedIndexes.length) {
    const selectedFiles = requestedIndexes.map((index) => stats.files[index - 1]).filter(Boolean);
    selectedCount = selectedFiles.length;
    selectedLength = selectedFiles.reduce((sum, file) => sum + Number(file.length || 0), 0);
    const removeUnselected = requestedIndexes.length < stats.fileCount ? 'true' : 'false';
    await rpcWith(config, 'aria2.changeOption', [task.gid, {
      'select-file': indexSpec(requestedIndexes),
      'bt-remove-unselected-file': removeUnselected
    }], 0);
  }
  if (status === 'paused' && !started) {
    const targetFiles = requestedIndexes.length
      ? requestedIndexes.map((index) => stats.files[index - 1]).filter(Boolean)
      : stats.files.filter(fileSelected);
    const prepared = clearEmptyPlaceholders(task, targetFiles);
    if (prepared.conflict) {
      fail('下载目录中已存在同名文件，且没有断点续传记录，请先删除该文件再重新下载', 'FILE_CONFLICT');
    }
  }
  if (status === 'paused') {
    await rpcWith(config, 'aria2.unpause', [task.gid], 0);
  }
  notifyDownloadsChanged();
  return {
    ok: true,
    gid: String(task.gid || gid),
    status: status === 'paused' ? 'active' : status,
    started: true,
    fileCount: stats.fileCount,
    selectedCount,
    selectedLength
  };
}

async function taskPause(input) {
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  await rpcWith(config, 'aria2.pause', [gid], 0);
  notifyDownloadsChanged();
  return { ok: true, gid };
}

async function taskResume(input) {
  return await taskStart(input || {});
}

async function taskCancel(input) {
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  try {
    await rpcWith(config, 'aria2.remove', [gid], 0);
  } catch (error) {
    if (String(error.message || '').toLowerCase().indexOf('not found') < 0) throw error;
  }
  notifyDownloadsChanged();
  return { ok: true, gid };
}

function safeRemoveDownloadPath(relative) {
  if (!relative) return false;
  try {
    fs.stat(DOWNLOAD_KEY, relative);
  } catch (error) {
    return false;
  }
  try {
    fs.remove(DOWNLOAD_KEY, relative);
    return true;
  } catch (error) {
    return false;
  }
}

async function cleanupUnstartedArtifacts(resolved) {
  const task = resolved.task;
  const parent = resolved.parent;
  const candidates = [];
  const add = (relative) => {
    if (relative && candidates.indexOf(relative) < 0) candidates.push(relative);
  };
  [parent, task].forEach((item) => {
    if (!item) return;
    taskFileList(item).forEach((file) => {
      const relative = relativeDownloadPath(file.path || '');
      if (!relative) return;
      if (/\.torrent$/i.test(relative)) add(relative);
      add(relative + '.aria2');
    });
  });
  const bittorrent = task.bittorrent && typeof task.bittorrent === 'object' ? task.bittorrent : {};
  const info = bittorrent.info && typeof bittorrent.info === 'object' ? bittorrent.info : null;
  if (task.dir && info && info.name) {
    add(relativeDownloadPath(joinPath(String(task.dir), String(info.name) + '.aria2')));
  }
  let removed = 0;
  candidates.forEach((relative) => {
    if (safeRemoveDownloadPath(relative)) removed += 1;
  });
  return removed;
}

async function removeTaskRecord(config, gid) {
  // forceRemove 对 active/paused 任务立即生效；普通 remove 只适合 waiting。
  try {
    await rpcWith(config, 'aria2.forceRemove', [gid], 0);
  } catch (error) {
    try { await rpcWith(config, 'aria2.remove', [gid], 0); } catch (ignored) {}
  }
  // remove 之后任务会短暂处于 removed 状态，立即 clear 可能还拿不到结果记录。
  for (let attempt = 0; attempt < 6; attempt += 1) {
    try {
      await rpcWith(config, 'aria2.removeDownloadResult', [gid], 0);
      return;
    } catch (error) {}
  }
}

async function taskDelete(input) {
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  const cleanup = Boolean(input && input.cleanup);
  let resolved = null;
  try {
    resolved = await resolveTask(config, gid);
  } catch (error) {
    resolved = null;
  }
  if (cleanup && resolved) await cleanupUnstartedArtifacts(resolved);
  const gids = [];
  if (resolved && resolved.task && resolved.task.gid) gids.push(String(resolved.task.gid));
  if (resolved && resolved.parent && resolved.parent.gid
      && gids.indexOf(String(resolved.parent.gid)) < 0) {
    gids.push(String(resolved.parent.gid));
  }
  if (!gids.length) gids.push(gid);
  for (let index = 0; index < gids.length; index += 1) {
    await removeTaskRecord(config, gids[index]);
  }
  notifyDownloadsChanged();
  return { ok: true, gid, cleanup, removedTasks: gids.length };
}

async function taskFileDelete(input) {
  const gid = requireGid(input);
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  let resolved;
  try {
    resolved = await resolveTask(config, gid);
  } catch (error) {
    fail('任务不存在', 'NOT_FOUND');
  }
  const task = resolved.task;
  if (task.status === 'active' || task.status === 'waiting') {
    fail('请先取消任务，再删除文件', 'TASK_ACTIVE');
  }
  const candidates = [];
  const add = (relative) => {
    if (relative && candidates.indexOf(relative) < 0) candidates.push(relative);
  };
  [resolved.parent, task].forEach((item) => {
    if (!item) return;
    taskFileList(item).forEach((file) => {
      const relative = relativeDownloadPath(file.path || '');
      if (!relative) return;
      if (/\.torrent$/i.test(relative)) add(relative);
      add(relative + '.aria2');
    });
  });
  if (task.dir) {
    const bittorrent = task.bittorrent && typeof task.bittorrent === 'object' ? task.bittorrent : {};
    const info = bittorrent.info && typeof bittorrent.info === 'object' ? bittorrent.info : null;
    if (info && info.name) add(relativeDownloadPath(joinPath(String(task.dir), String(info.name) + '.aria2')));
  }
  const dataFiles = taskFileList(task)
    .filter((file) => fileSelected(file))
    .map((file) => relativeDownloadPath(file.path || ''))
    .filter(Boolean);
  dataFiles.forEach(add);
  if (!candidates.length) fail('任务没有可删除的本地文件', 'FILE_NOT_FOUND');
  let deleted = 0;
  let missing = 0;
  candidates.forEach((relative) => {
    try {
      fs.stat(DOWNLOAD_KEY, relative);
    } catch (error) {
      missing += 1;
      return;
    }
    try {
      fs.remove(DOWNLOAD_KEY, relative);
      deleted += 1;
    } catch (error) {
      missing += 1;
    }
  });
  notifyDownloadsChanged();
  return { ok: true, gid, deleted, missing };
}

function settingInputHas(input, key) {
  return Boolean(input && Object.prototype.hasOwnProperty.call(input, key));
}

function uploadLimitFromInput(input, fallback) {
  if (!input || (!settingInputHas(input, 'uploadLimitKb') && !settingInputHas(input, 'uploadLimit'))) {
    return normalizeUploadLimit(fallback || 0);
  }
  if (settingInputHas(input, 'uploadLimitKb')) {
    const kb = Number(input.uploadLimitKb);
    if (!Number.isFinite(kb) || kb < 0) fail('上传上限必须是非负数字', 'PARAM_INVALID');
    return normalizeUploadLimit(kb * 1024);
  }
  return normalizeUploadLimit(input.uploadLimit);
}

async function settingsGet() {
  const settings = readSettings();
  const trackers = readTrackers(settings);
  const uploadLimit = normalizeUploadLimit(settings.uploadLimit || 0);
  const seedRatio = normalizeSeedRatio(settings.seedRatio === undefined ? 1 : settings.seedRatio);
  return {
    trackers,
    count: trackers.length,
    uploadLimit,
    uploadLimitKb: Math.round(uploadLimit / 1024),
    seedRatio
  };
}

async function settingsSet(input) {
  const payload = input || {};
  const settings = readSettings();
  const trackers = settingInputHas(payload, 'trackers')
    ? normalizeTrackers(payload)
    : readTrackers(settings);
  const uploadLimit = uploadLimitFromInput(payload, settings.uploadLimit || 0);
  const seedRatio = settingInputHas(payload, 'seedRatio')
    ? normalizeSeedRatio(payload.seedRatio)
    : normalizeSeedRatio(settings.seedRatio === undefined ? 1 : settings.seedRatio);
  settings.trackers = trackers;
  settings.uploadLimit = uploadLimit;
  settings.seedRatio = seedRatio;
  saveSettings(settings);
  const config = readDaemonConfig(settings);
  let applied = false;
  let warning = '';
  if (config) {
    try {
      await applyGlobalSettings(config, trackers, uploadLimit, seedRatio);
      applied = true;
    } catch (error) {
      warning = `保存成功，推送失败：${error && error.message ? error.message : '未知错误'}`;
    }
  }
  return {
    trackers,
    count: trackers.length,
    uploadLimit,
    uploadLimitKb: Math.round(uploadLimit / 1024),
    seedRatio,
    applied,
    warning
  };
}

async function trackerGet() {
  const settings = readSettings();
  const trackers = readTrackers(settings);
  return { trackers, count: trackers.length };
}

async function trackerSet(input) {
  const settings = readSettings();
  const trackers = normalizeTrackers(input || {});
  settings.trackers = trackers;
  saveSettings(settings);
  const config = readDaemonConfig(settings);
  let applied = false;
  let warning = '';
  if (config) {
    try {
      await applyTrackers(config, trackers);
      applied = true;
    } catch (error) {
      warning = `保存成功，推送失败：${error && error.message ? error.message : '未知错误'}`;
    }
  }
  return { trackers, count: trackers.length, applied, warning };
}

async function daemonStatus() {
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  const version = await rpcWith(config, 'aria2.getVersion', [], 0);
  const global = await rpcWith(config, 'aria2.getGlobalStat', [], 0);
  return {
    running: true,
    version: version.version || config.version || '',
    downloadSpeed: Number(global.downloadSpeed || 0),
    uploadSpeed: Number(global.uploadSpeed || 0),
    numActive: Number(global.numActive || 0),
    numWaiting: Number(global.numWaiting || 0),
    numStopped: Number(global.numStopped || 0)
  };
}

async function daemonRestart() {
  const settings = readSettings();
  const old = readDaemonConfig(settings);
  if (old) {
    try { await rpcWith(old, 'aria2.saveSession', [], 0); } catch (error) {}
    try { await rpcWith(old, 'aria2.forceShutdown', [], 0); } catch (error) {}
    if (old.handle) {
      try { process.stop(old.handle); } catch (error) {}
    }
    settings.daemon = null;
    saveSettings(settings);
  }
  const config = await ensureDaemon(settings);
  notifyDownloadsChanged();
  return {
    running: true,
    version: config.version || '',
    port: config.port
  };
}

async function daemonStart() {
  const settings = readSettings();
  const config = await ensureDaemon(settings);
  return {
    running: true,
    version: config.version || '',
    port: config.port
  };
}

async function daemonStop() {
  const settings = readSettings();
  const config = readDaemonConfig(settings);
  if (!config) return { running: false };
  try { await rpcWith(config, 'aria2.saveSession', [], 0); } catch (error) {}
  try { await rpcWith(config, 'aria2.forceShutdown', [], 0); } catch (error) {}
  if (config.handle) {
    try { process.stop(config.handle); } catch (error) {}
  }
  settings.daemon = null;
  saveSettings(settings);
  return { running: false };
}

function requireGid(input) {
  const gid = String((input && input.gid) || '').trim();
  if (!gid) fail('gid 必填', 'PARAM_INVALID');
  return gid;
}

export {
  taskList,
  taskAdd,
  taskAddTorrent,
  taskFiles,
  taskStart,
  taskPause,
  taskResume,
  taskCancel,
  taskDelete,
  taskFileDelete,
  settingsGet,
  settingsSet,
  trackerGet,
  trackerSet,
  daemonStatus,
  daemonRestart,
  daemonStart,
  daemonStop
};
