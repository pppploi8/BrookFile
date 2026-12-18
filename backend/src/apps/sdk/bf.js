/* BrookFile 页面 SDK v1 */
(function () {
  'use strict';
  var APP = window.BF_APP || {};
  var appId = APP.id || APP.appId || '';
  var apiBase = (APP.api || '/api/apps') + '/' + appId;
  var siteBase = apiBase + '/site/' + (APP.revision ? 'v' + APP.revision + '/' : '');
  var tunnels = APP.tunnels || [];
  var bridgeMode = APP.mode === 'widget';
  var useBridge = bridgeMode && !!(window.parent && window.parent !== window);

  function fail(code, message) {
    var err = new Error(message || code || 'FAIL');
    err.fail_code = code || 'INTERNAL_ERROR';
    return err;
  }

  function httpCall(method, params, options) {
    var opts = options || {};
    var timeout = opts.timeout || 30000;
    var controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
    var timer = null;
    if (controller) {
      timer = setTimeout(function () { controller.abort(); }, timeout);
    }
    return fetch(apiBase + '/' + method, {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(params === undefined ? {} : params),
      signal: controller ? controller.signal : undefined
    }).then(function (res) {
      return res.text().then(function (text) {
        var data;
        try { data = text ? JSON.parse(text) : {}; } catch (e) { throw fail('INTERNAL_ERROR'); }
        if (!res.ok) throw fail(res.status === 401 ? 'NOT_LOGGED_IN' : 'HTTP_' + res.status);
        if (!data.success) throw fail(data.fail_code, data.message || data.detail);
        return data.data === undefined ? null : data.data;
      });
    }).catch(function (err) {
      if (err && err.name === 'AbortError') throw fail('APP_TIMEOUT');
      throw err;
    }).finally(function () {
      if (timer) clearTimeout(timer);
    });
  }

  var bridgePending = {};
  var bridgeSeq = 0;

  function postBridge(type, payload) {
    if (!useBridge) return;
    try {
      window.parent.postMessage(Object.assign({ type: type }, payload || {}), window.location.origin);
    } catch (e) {}
  }

  function bridgeCall(method, params, options) {
    var opts = options || {};
    var timeout = opts.timeout || 30000;
    return new Promise(function (resolve, reject) {
      if (!useBridge) {
        reject(fail('APP_BRIDGE_UNAVAILABLE'));
        return;
      }
      var id = 'b' + (++bridgeSeq) + '_' + Date.now();
      var timer = setTimeout(function () {
        if (!bridgePending[id]) return;
        delete bridgePending[id];
        reject(fail('APP_TIMEOUT'));
      }, timeout);
      bridgePending[id] = { resolve: resolve, reject: reject, timer: timer };
      try {
        window.parent.postMessage({
          type: 'bf:bridge-call',
          id: id,
          appId: appId,
          method: method,
          params: params === undefined ? {} : params
        }, window.location.origin);
      } catch (e) {
        clearTimeout(timer);
        delete bridgePending[id];
        reject(fail('APP_BRIDGE_UNAVAILABLE'));
      }
    });
  }

  function call(method, params, options) {
    return useBridge ? bridgeCall(method, params, options) : httpCall(method, params, options);
  }

  function handleBridgeResult(frame) {
    var entry = bridgePending[frame.id];
    if (!entry) return;
    delete bridgePending[frame.id];
    if (entry.timer) clearTimeout(entry.timer);
    if (frame.success) {
      entry.resolve(frame.data === undefined ? null : frame.data);
    } else {
      entry.reject(fail(frame.fail_code || 'INTERNAL_ERROR', frame.message || frame.detail));
    }
  }

  var pushHandlers = [];
  var pushSocket = null;
  var pushRetry = 0;
  var pushClosed = false;
  var bridgePushSubscribed = false;

  function ensurePush() {
    if (useBridge) {
      if (!bridgePushSubscribed && appId && pushHandlers.length > 0) {
        bridgePushSubscribed = true;
        postBridge('bf:bridge-subscribe', { appId: appId });
      }
      return;
    }
    if (pushSocket || !appId || pushClosed) return;
    try {
      var proto = location.protocol === 'https:' ? 'wss' : 'ws';
      pushSocket = new WebSocket(proto + '://' + location.host + apiBase + '/ws');
    } catch (e) { return; }
    pushSocket.onopen = function () { pushRetry = 0; };
    pushSocket.onmessage = function (event) {
      var frame;
      try { frame = JSON.parse(event.data); } catch (e) { return; }
      if (frame && frame.t === 'msg') {
        for (var i = 0; i < pushHandlers.length; i++) {
          try { pushHandlers[i](frame.data); } catch (e) {}
        }
      }
    };
    pushSocket.onclose = function () {
      pushSocket = null;
      if (!pushClosed && pushRetry < 10) {
        var delay = Math.min(30000, 1000 * Math.pow(2, pushRetry++));
        setTimeout(ensurePush, delay);
      }
    };
  }

  function onPush(handler) {
    if (useBridge) {
      if (typeof handler === 'function') {
        pushHandlers.push(handler);
        ensurePush();
      }
      return function () {
        var index = pushHandlers.indexOf(handler);
        if (index >= 0) pushHandlers.splice(index, 1);
        if (pushHandlers.length === 0 && bridgePushSubscribed) {
          bridgePushSubscribed = false;
          postBridge('bf:bridge-unsubscribe', { appId: appId });
        }
      };
    }
    if (typeof handler === 'function') {
      pushHandlers.push(handler);
      ensurePush();
    }
    return function () {
      var index = pushHandlers.indexOf(handler);
      if (index >= 0) pushHandlers.splice(index, 1);
      if (pushHandlers.length === 0) {
        pushClosed = true;
        if (pushSocket) pushSocket.close();
      }
    };
  }

  var bridgeChannels = {};

  function bridgeChannel(name) {
    var key = String(name || '');
    var state = bridgeChannels[key];
    if (!state) {
      state = { apis: [], open: false };
      bridgeChannels[key] = state;
      postBridge('bf:bridge-channel-open', { appId: appId, channel: key });
    }
    var handlers = [];
    var api = {
      name: key,
      onmessage: null,
      onopen: null,
      onclose: null,
      onpeers: null,
      onMessage: function (handler) {
        if (typeof handler === 'function') handlers.push(handler);
        return api;
      },
      send: function (data) {
        if (!state.open) throw fail('APP_CHANNEL_CLOSED');
        postBridge('bf:bridge-channel-send', { appId: appId, channel: key, data: data });
        return api;
      },
      broadcast: function (data) {
        return api.send(data);
      },
      peers: function () { return []; },
      close: function () {
        var index = state.apis.indexOf(entry);
        if (index >= 0) state.apis.splice(index, 1);
        if (!state.apis.length) {
          delete bridgeChannels[key];
          postBridge('bf:bridge-channel-close', { appId: appId, channel: key });
        }
      }
    };
    var entry = { api: api, handlers: handlers };
    state.apis.push(entry);
    if (state.open) {
      setTimeout(function () {
        if (state.open && typeof api.onopen === 'function') try { api.onopen(); } catch (e) {}
      }, 0);
    }
    return api;
  }

  function channel(name) {
    if (useBridge) return bridgeChannel(name);
    var handlers = [];
    var peers = [];
    var socket = null;
    var retry = 0;
    var closed = false;
    var api = {
      name: name,
      onmessage: null,
      onopen: null,
      onclose: null,
      onpeers: null,
      onMessage: function (handler) {
        if (typeof handler === 'function') handlers.push(handler);
        return api;
      },
      send: function (data) {
        if (!socket || socket.readyState !== 1) throw fail('APP_CHANNEL_CLOSED');
        socket.send(JSON.stringify({ t: 'msg', data: data }));
        return api;
      },
      broadcast: function (data) {
        return api.send(data);
      },
      peers: function () { return peers.slice(); },
      close: function () {
        closed = true;
        if (socket) socket.close();
      }
    };

    function open() {
      try {
        var proto = location.protocol === 'https:' ? 'wss' : 'ws';
        socket = new WebSocket(proto + '://' + location.host + apiBase + '/ws/' + encodeURIComponent(name));
      } catch (e) { return; }
      socket.onopen = function () {
        retry = 0;
        if (typeof api.onopen === 'function') try { api.onopen(); } catch (e) {}
      };
      socket.onmessage = function (event) {
        var frame;
        try { frame = JSON.parse(event.data); } catch (e) { return; }
        if (!frame) return;
        if (frame.t === 'msg') {
          for (var i = 0; i < handlers.length; i++) {
            try { handlers[i](frame.data, frame.from); } catch (e) {}
          }
          if (typeof api.onmessage === 'function') try { api.onmessage(frame.data, frame.from); } catch (e) {}
        } else if (frame.t === 'peers') {
          peers = frame.peers || [];
          if (typeof api.onpeers === 'function') try { api.onpeers(peers); } catch (e) {}
        }
      };
      socket.onclose = function () {
        socket = null;
        if (typeof api.onclose === 'function') try { api.onclose(); } catch (e) {}
        if (!closed && retry < 10) {
          setTimeout(open, Math.min(30000, 1000 * Math.pow(2, retry++)));
        }
      };
    }

    open();
    return api;
  }

  function tunnel(name) {
    var decl = null;
    for (var i = 0; i < tunnels.length; i++) {
      if (tunnels[i].name === name) { decl = tunnels[i]; break; }
    }
    var base = apiBase + '/tunnel/' + encodeURIComponent(name) + '/';
    var wsBase = apiBase + '/tunnel/' + encodeURIComponent(name);
    return {
      name: name,
      type: decl ? decl.type : '',
      url: function (path) { return base + String(path || '').replace(/^\//, ''); },
      request: function (path, init) {
        return fetch(base + String(path || '').replace(/^\//, ''), Object.assign({ credentials: 'same-origin' }, init || {}))
          .then(function (res) {
            if (res.status === 503) throw fail('APP_TUNNEL_OFFLINE');
            return res;
          });
      },
      connect: function () {
        var proto = location.protocol === 'https:' ? 'wss' : 'ws';
        return new WebSocket(proto + '://' + location.host + wsBase);
      }
    };
  }

  function file(method, params, options) {
    var opts = options || {};
    if (opts.onProgress || opts.onRetry || opts.signal || opts.retry === true || opts.expectedSize) {
      return streamFile(method, params, opts);
    }
    return blobFile(method, params);
  }

  function rangeRead(method, params, start, length, options) {
    var opts = options || {};
    var offset = Math.floor(Number(start) || 0);
    var size = Math.floor(Number(length) || 0);
    if (useBridge) return Promise.reject(fail('APP_FILE_BRIDGE_UNSUPPORTED'));
    if (offset < 0 || size <= 0) return Promise.reject(fail('APP_RANGE_INVALID'));
    var timeout = opts.timeout === undefined ? 60000 : Math.max(0, Number(opts.timeout) || 0);
    var retries = opts.retry === undefined ? 1 : Math.max(0, Math.floor(Number(opts.retry) || 0));
    var externalSignal = opts.signal || null;

    function abortError() {
      var err = new Error('aborted');
      err.name = 'AbortError';
      return err;
    }

    function attemptOnce() {
      if (externalSignal && externalSignal.aborted) return Promise.reject(abortError());
      var controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
      var timer = null;
      function onAbort() { if (controller) controller.abort(); }
      if (externalSignal) externalSignal.addEventListener('abort', onAbort, { once: true });
      if (controller && timeout > 0) {
        timer = setTimeout(function () { controller.abort(); }, timeout);
      }
      var headers = { 'Content-Type': 'application/json', 'Accept': 'application/octet-stream' };
      headers['Range'] = 'bytes=' + offset + '-' + (offset + size - 1);
      return fetch(apiBase + '/' + method, {
        method: 'POST',
        credentials: 'same-origin',
        headers: headers,
        body: JSON.stringify(params === undefined ? {} : params),
        signal: controller ? controller.signal : undefined
      }).then(function (res) {
        if (timer) { clearTimeout(timer); timer = null; }
        if (res.status === 416) throw fail('APP_RANGE_NOT_SATISFIABLE');
        if (res.headers.get('X-BF-File') !== '1') {
          return res.text().then(function (text) {
            var data;
            try { data = text ? JSON.parse(text) : {}; } catch (e) { throw fail('INTERNAL_ERROR'); }
            if (!data.success) throw fail(data.fail_code, data.detail || data.message);
            throw fail('APP_FILE_RESPONSE');
          });
        }
        if (!res.ok) throw fail(res.status === 401 ? 'NOT_LOGGED_IN' : 'HTTP_' + res.status);
        if (res.status !== 206) throw fail('APP_RANGE_UNSUPPORTED');
        var cr = /^bytes\s+(\d+)-(\d+)\/(\d+|\*)$/i.exec(res.headers.get('Content-Range') || '');
        if (!cr || parseInt(cr[1], 10) !== offset) throw fail('APP_RANGE_INVALID');
        var total = cr[3] === '*' ? 0 : parseInt(cr[3], 10);
        return res.arrayBuffer().then(function (data) {
          return { data: data, offset: offset, total: total || (offset + data.byteLength) };
        });
      }).catch(function (err) {
        if (timer) clearTimeout(timer);
        if (err && err.name === 'AbortError') {
          if (externalSignal && externalSignal.aborted) throw abortError();
          throw fail('APP_TIMEOUT');
        }
        throw err;
      }).finally(function () {
        if (externalSignal) externalSignal.removeEventListener('abort', onAbort);
      });
    }

    function run(left) {
      return attemptOnce().catch(function (err) {
        var code = err && err.fail_code;
        if (left <= 0 || code === 'NOT_LOGGED_IN' || code === 'APP_RANGE_NOT_SATISFIABLE' || code === 'APP_RANGE_UNSUPPORTED' || code === 'APP_RANGE_INVALID' || code === 'APP_FILE_RESPONSE') {
          throw err;
        }
        return new Promise(function (resolve) { setTimeout(resolve, 300); }).then(function () {
          return run(left - 1);
        });
      });
    }

    return run(retries);
  }

  function openFile(method, params, options) {
    var opts = options || {};
    var expected = Math.floor(Number(opts.expectedSize) || 0);
    var handle = {
      size: expected > 0 ? expected : 0,
      read: function (start, length, readOptions) {
        var merged = Object.assign({}, opts, readOptions || {});
        return rangeRead(method, params, start, length, merged).then(function (res) {
          if (res.total > 0) handle.size = res.total;
          return res;
        });
      },
      stream: function (streamOptions) {
        var sopts = Object.assign({}, opts, streamOptions || {});
        var chunkSize = Math.floor(Number(sopts.chunkSize) || 0) || 131072;
        var offset = Math.max(0, Math.floor(Number(sopts.start) || 0));
        var finished = false;
        var iterator = {
          next: function () {
            if (finished) return Promise.resolve({ done: true, value: undefined });
            if (handle.size > 0 && offset >= handle.size) {
              finished = true;
              return Promise.resolve({ done: true, value: undefined });
            }
            var want = handle.size > 0 ? Math.min(chunkSize, handle.size - offset) : chunkSize;
            if (want <= 0) {
              finished = true;
              return Promise.resolve({ done: true, value: undefined });
            }
            return handle.read(offset, want, sopts).then(function (res) {
              var data = res.data;
              if (!data || data.byteLength === 0) {
                finished = true;
                return { done: true, value: undefined };
              }
              var value = { offset: offset, data: data, total: res.total };
              offset += data.byteLength;
              if (res.total > 0 && offset >= res.total) finished = true;
              return { done: false, value: value };
            });
          },
          return: function () {
            finished = true;
            return Promise.resolve({ done: true, value: undefined });
          }
        };
        if (typeof Symbol !== 'undefined' && Symbol.asyncIterator) {
          var iterable = {};
          iterable[Symbol.asyncIterator] = function () { return iterator; };
          return iterable;
        }
        return iterator;
      }
    };
    return handle;
  }

  function blobFile(method, params) {
    var controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
    var timer = null;
    if (controller) timer = setTimeout(function () { controller.abort(); }, 120000);
    return fetch(apiBase + '/' + method, {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json', 'Accept': 'application/octet-stream' },
      body: JSON.stringify(params === undefined ? {} : params),
      signal: controller ? controller.signal : undefined
    }).then(function (res) {
      var isFile = res.headers.get('X-BF-File') === '1';
      if (!isFile) {
        return res.text().then(function (text) {
          var data;
          try { data = text ? JSON.parse(text) : {}; } catch (e) { throw fail('INTERNAL_ERROR'); }
          if (!data.success) throw fail(data.fail_code, data.detail || data.message);
          throw fail('APP_FILE_RESPONSE');
        });
      }
      if (!res.ok) throw fail(res.status === 401 ? 'NOT_LOGGED_IN' : 'HTTP_' + res.status);
      return res.blob();
    }).catch(function (err) {
      if (err && err.name === 'AbortError') throw fail('APP_TIMEOUT');
      throw err;
    }).finally(function () {
      if (timer) clearTimeout(timer);
    });
  }

  function streamFile(method, params, opts) {
    var url = apiBase + '/' + method;
    var chunks = [];
    var offset = 0;
    var total = 0;
    var expectedSize = parseInt(opts.expectedSize, 10);
    if (!isFinite(expectedSize) || expectedSize <= 0) expectedSize = 0;
    var attempts = 0;
    var retryDelay = opts.retryDelay === undefined ? 1000 : Math.max(0, opts.retryDelay);
    var idleTimeout = opts.idleTimeout === undefined ? 60000 : Math.max(0, opts.idleTimeout);
    var externalSignal = opts.signal || null;
    var retryEnabled = opts.retry !== false;

    function displayTotal() {
      return total || expectedSize || 0;
    }

    function abortError() {
      var err = new Error('aborted');
      err.name = 'AbortError';
      return err;
    }

    function report(loaded, size) {
      if (typeof opts.onProgress !== 'function') return;
      try { opts.onProgress(loaded, size || 0); } catch (e) {}
    }

    function sleep(ms) {
      return new Promise(function (resolve, reject) {
        if (externalSignal && externalSignal.aborted) return reject(abortError());
        var timer = null;
        function cleanup() {
          if (externalSignal) externalSignal.removeEventListener('abort', onAbort);
        }
        function onAbort() {
          if (timer) clearTimeout(timer);
          cleanup();
          reject(abortError());
        }
        function done() {
          cleanup();
          resolve();
        }
        if (externalSignal) externalSignal.addEventListener('abort', onAbort, { once: true });
        timer = setTimeout(done, ms);
      });
    }

    function permanent(err) {
      var code = err && err.fail_code;
      if (!code) return false;
      if (
        code === 'NOT_LOGGED_IN' ||
        code === 'APP_FILE_RESPONSE' ||
        code === 'APP_RANGE_NOT_SATISFIABLE' ||
        code === 'APP_NOT_FOUND' ||
        code === 'APP_UNAVAILABLE' ||
        code === 'APP_NO_DATA_DIR' ||
        code === 'APP_METHOD_INVALID' ||
        code === 'BOOK_NOT_FOUND' ||
        code === 'FILE_NOT_FOUND' ||
        code === 'PATH_INVALID'
      ) return true;
      return /^HTTP_4/.test(code) && code !== 'HTTP_408' && code !== 'HTTP_429';
    }

    function readBody(res, touch) {
      if (!res.body || typeof res.body.getReader !== 'function') {
        return res.blob().then(function (blob) {
          if (offset > 0) {
            chunks = [];
            offset = 0;
          }
          chunks.push(blob);
          offset += blob.size;
          report(offset, displayTotal());
        });
      }
      var reader = res.body.getReader();
      function pump() {
        return reader.read().then(function (step) {
          if (step.done) return;
          if (step.value && step.value.byteLength) {
            chunks.push(step.value);
            offset += step.value.byteLength;
            report(offset, displayTotal());
          }
          touch();
          return pump();
        });
      }
      return pump();
    }

    function attempt() {
      if (externalSignal && externalSignal.aborted) return Promise.reject(abortError());
      var controller = typeof AbortController !== 'undefined' ? new AbortController() : null;
      var timer = null;
      var onAbort = function () { if (controller) controller.abort(); };
      if (externalSignal) externalSignal.addEventListener('abort', onAbort, { once: true });

      function touch() {
        if (!controller || idleTimeout <= 0) return;
        if (timer) clearTimeout(timer);
        timer = setTimeout(function () { controller.abort(); }, idleTimeout);
      }

      function cleanup() {
        if (timer) clearTimeout(timer);
        if (externalSignal) externalSignal.removeEventListener('abort', onAbort);
      }

      touch();
      var headers = { 'Content-Type': 'application/json', 'Accept': 'application/octet-stream' };
      if (offset > 0) headers['Range'] = 'bytes=' + offset + '-';

      return fetch(url, {
        method: 'POST',
        credentials: 'same-origin',
        headers: headers,
        body: JSON.stringify(params === undefined ? {} : params),
        signal: controller ? controller.signal : undefined
      }).then(function (res) {
        var isFile = res.headers.get('X-BF-File') === '1';
        if (!isFile) {
          return res.text().then(function (text) {
            var data;
            try { data = text ? JSON.parse(text) : {}; } catch (e) {
              throw fail(res.status === 401 ? 'NOT_LOGGED_IN' : 'HTTP_' + res.status);
            }
            if (!data.success) throw fail(data.fail_code, data.detail || data.message);
            throw fail('APP_FILE_RESPONSE');
          });
        }
        if (!res.ok) {
          if (res.status === 416) {
            if (offset > 0) {
              chunks = [];
              offset = 0;
              total = 0;
              throw fail('APP_RANGE_RESET');
            }
            throw fail('APP_RANGE_NOT_SATISFIABLE');
          }
          throw fail(res.status === 401 ? 'NOT_LOGGED_IN' : 'HTTP_' + res.status);
        }

        var contentLength = parseInt(res.headers.get('Content-Length') || '', 10);
        if (!isFinite(contentLength) || contentLength < 0) contentLength = -1;
        var contentRange = /^bytes\s+(\d+)-(\d+)\/(\d+|\*)$/i.exec(res.headers.get('Content-Range') || '');
        var rangeStart = -1;
        var rangeTotal = -1;
        if (contentRange) {
          rangeStart = parseInt(contentRange[1], 10);
          rangeTotal = contentRange[3] === '*' ? -1 : parseInt(contentRange[3], 10);
        }

        if (res.status === 200) {
          if (offset > 0) {
            chunks = [];
            offset = 0;
          }
          if (contentLength >= 0) total = contentLength;
        } else if (res.status === 206) {
          if (rangeStart >= 0 && rangeStart !== offset) {
            chunks = [];
            offset = 0;
            total = 0;
            throw fail('APP_RANGE_RESET');
          }
          if (rangeTotal >= 0) total = rangeTotal;
          else if (offset > 0 && contentLength >= 0) total = offset + contentLength;
        }

        report(offset, displayTotal());
        return readBody(res, touch).then(function () {
          if (total > 0 && offset < total) throw fail('APP_DOWNLOAD_INCOMPLETE');
        });
      }).catch(function (err) {
        cleanup();
        if (externalSignal && externalSignal.aborted) throw abortError();
        if (permanent(err) || !retryEnabled) throw err;
        attempts++;
        if (typeof opts.onRetry === 'function') {
          try { opts.onRetry(attempts, err); } catch (e) {}
        }
        return sleep(retryDelay).then(attempt);
      }).then(function (value) {
        cleanup();
        return value;
      });
    }

    return attempt().then(function () {
      if (total > 0 && offset < total) throw fail('APP_DOWNLOAD_INCOMPLETE');
      if (!total) total = offset;
      report(offset, total);
      return new Blob(chunks, { type: opts.mime || 'application/octet-stream' });
    });
  }

  function save(method, fileOrBlob, params) {
    return call(method, params === undefined ? {} : params).then(function (target) {
      var upload = target && target.__bfUpload;
      if (!upload || !upload.token) throw fail('APP_UPLOAD_TARGET');
      var form = new FormData();
      var name = upload.name || (fileOrBlob && fileOrBlob.name) || 'file';
      form.append('file', fileOrBlob, name);
      return fetch(apiBase + '/upload?ticket=' + encodeURIComponent(upload.token), {
        method: 'POST',
        credentials: 'same-origin',
        body: form
      }).then(function (res) {
        return res.json();
      }).then(function (data) {
        if (!data.success) throw fail(data.fail_code, data.detail || data.message);
        return data.data;
      });
    });
  }

  var listeners = [];
  var readyEmitted = false;
  var themeHandlers = [];

  function ready(handler) {
    if (readyEmitted) {
      try { handler(); } catch (e) {}
      return;
    }
    listeners.push(handler);
  }

  document.addEventListener('DOMContentLoaded', function () {
    readyEmitted = true;
    for (var i = 0; i < listeners.length; i++) {
      try { listeners[i](); } catch (e) {}
    }
    listeners = [];
  });

  function open(url, options) {
    var opts = options || {};
    if (opts.blank === false) {
      location.href = url;
    } else {
      window.open(url, '_blank');
    }
  }

  function currentTheme() {
    try {
      var query = new URLSearchParams(location.search).get('theme');
      if (query === 'dark' || query === 'light' || query === 'ink') return query;
      var saved = localStorage.getItem('theme');
      if (saved === 'dark' || saved === 'light' || saved === 'ink') return saved;
      if (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches) return 'dark';
    } catch (e) {}
    return 'light';
  }

  function applyTheme(theme) {
    if (theme !== 'dark' && theme !== 'light' && theme !== 'ink') return;
    var root = document.documentElement;
    if (theme === 'dark') root.classList.add('dark');
    else root.classList.remove('dark');
    if (theme === 'ink') root.classList.add('ink');
    else root.classList.remove('ink');
    root.dataset.theme = theme;
    root.style.colorScheme = theme === 'dark' ? 'dark' : 'light';
    for (var i = 0; i < themeHandlers.length; i++) {
      try { themeHandlers[i](theme); } catch (e) {}
    }
    try {
      document.dispatchEvent(new CustomEvent('bf:theme', { detail: theme }));
    } catch (e) {}
  }

  applyTheme(currentTheme());

  var chromeActionHandlers = [];
  var chromeActions = [];
  var chromeCloseHandlers = [];
  var chromeFullscreenHandlers = [];
  var chromeFullscreen = false;
  var chromeTitleVisible = true;
  var chromeTitleOverlay = false;
  var chromeInsetTop = 0;
  var chromeInsetHandlers = [];

  function postChrome(type, payload) {
    if (!window.parent || window.parent === window) return;
    try {
      window.parent.postMessage(Object.assign({ type: type }, payload || {}), window.location.origin);
    } catch (e) {}
  }

  function normalizeChromeAction(action) {
    if (!action) return null;
    var id = String(action.id || '');
    var label = String(action.label || '');
    if (!id || !label) return null;
    return { id: id, label: label, icon: action.icon ? String(action.icon) : '' };
  }

  function publishChromeActions() {
    postChrome('bf:chrome-actions', { actions: chromeActions.slice(0, 6) });
  }

  function setChromeTitle(title) {
    postChrome('bf:chrome-title', { title: String(title || '') });
  }

  function setChromeTitleVisible(visible) {
    chromeTitleVisible = visible !== false;
    postChrome('bf:chrome-title-visible', { visible: chromeTitleVisible });
  }

  function setChromeTitleOverlay(enabled) {
    chromeTitleOverlay = enabled === true;
    postChrome('bf:chrome-title-overlay', { enabled: chromeTitleOverlay });
  }

  function onChromeInset(handler) {
    if (typeof handler !== 'function') return function () {};
    chromeInsetHandlers.push(handler);
    try { handler(chromeInsetTop); } catch (e) {}
    return function () {
      var index = chromeInsetHandlers.indexOf(handler);
      if (index >= 0) chromeInsetHandlers.splice(index, 1);
    };
  }

  function publishChromeInset(top) {
    chromeInsetTop = Math.max(0, Number(top) || 0);
    for (var i = 0; i < chromeInsetHandlers.length; i++) {
      try { chromeInsetHandlers[i](chromeInsetTop); } catch (e) {}
    }
  }

  function setChromeActions(actions) {
    chromeActions = (Array.isArray(actions) ? actions : [])
      .map(normalizeChromeAction)
      .filter(function (action) { return !!action; })
      .slice(0, 6);
    publishChromeActions();
  }

  function addChromeAction(action) {
    var normalized = normalizeChromeAction(action);
    if (!normalized) return;
    var index = -1;
    for (var i = 0; i < chromeActions.length; i++) {
      if (chromeActions[i].id === normalized.id) { index = i; break; }
    }
    if (index >= 0) chromeActions.splice(index, 1, normalized);
    else chromeActions.push(normalized);
    chromeActions = chromeActions.slice(0, 6);
    publishChromeActions();
  }

  function removeChromeAction(id) {
    var value = String(id || '');
    if (!value) return;
    chromeActions = chromeActions.filter(function (action) { return action.id !== value; });
    publishChromeActions();
  }

  function clearChromeActions() {
    chromeActions = [];
    publishChromeActions();
  }

  function onChromeAction(handler) {
    if (typeof handler === 'function') chromeActionHandlers.push(handler);
    return function () {
      var index = chromeActionHandlers.indexOf(handler);
      if (index >= 0) chromeActionHandlers.splice(index, 1);
    };
  }

  function publishCloseGuard() {
    postChrome('bf:chrome-close-guard', { enabled: chromeCloseHandlers.length > 0 });
  }

  function onChromeBeforeClose(handler) {
    if (typeof handler !== 'function') return function () {};
    chromeCloseHandlers.push(handler);
    publishCloseGuard();
    return function () {
      var index = chromeCloseHandlers.indexOf(handler);
      if (index >= 0) chromeCloseHandlers.splice(index, 1);
      publishCloseGuard();
    };
  }

  function onChromeFullscreenChange(handler) {
    if (typeof handler === 'function') {
      chromeFullscreenHandlers.push(handler);
      try { handler(chromeFullscreen); } catch (e) {}
    }
    return function () {
      var index = chromeFullscreenHandlers.indexOf(handler);
      if (index >= 0) chromeFullscreenHandlers.splice(index, 1);
    };
  }

  function requestChromeFullscreen(action) {
    postChrome('bf:chrome-fullscreen', { action: String(action || 'toggle') });
  }

  async function handleChromeCloseRequest(requestId) {
    var allow = true;
    for (var i = 0; i < chromeCloseHandlers.length; i++) {
      try {
        var result = await chromeCloseHandlers[i]();
        if (result === false) {
          allow = false;
          break;
        }
      } catch (e) {
        allow = false;
        break;
      }
    }
    postChrome('bf:chrome-close-response', { requestId: String(requestId || ''), allow: allow });
  }

  if (typeof window.addEventListener === 'function') {
    window.addEventListener('storage', function (event) {
      if (event.key === 'theme' && event.newValue) applyTheme(event.newValue);
    });
    window.addEventListener('message', function (event) {
      if (event.origin !== window.location.origin) return;
      var data = event.data;
      if (!data) return;
      if (data.type === 'bf:theme' && data.theme) applyTheme(data.theme);
      if (data.type === 'bf:chrome-inset') {
        publishChromeInset(data.top);
        return;
      }
      if (data.type === 'bf:bridge-result') {
        handleBridgeResult(data);
        return;
      }
      if (data.type === 'bf:bridge-push' && data.appId === appId) {
        for (var p = 0; p < pushHandlers.length; p++) {
          try { pushHandlers[p](data.data); } catch (e) {}
        }
        return;
      }
      if (data.type === 'bf:bridge-channel-ready' && data.appId === appId) {
        var readyState = bridgeChannels[String(data.channel || '')];
        if (readyState) {
          readyState.open = true;
          for (var c = 0; c < readyState.apis.length; c++) {
            try {
              if (typeof readyState.apis[c].api.onopen === 'function') readyState.apis[c].api.onopen();
            } catch (e) {}
          }
        }
        return;
      }
      if (data.type === 'bf:bridge-channel-closed' && data.appId === appId) {
        var closedState = bridgeChannels[String(data.channel || '')];
        if (closedState) {
          closedState.open = false;
          for (var cc = 0; cc < closedState.apis.length; cc++) {
            try {
              if (typeof closedState.apis[cc].api.onclose === 'function') closedState.apis[cc].api.onclose();
            } catch (e) {}
          }
        }
        return;
      }
      if (data.type === 'bf:bridge-channel-data' && data.appId === appId) {
        var channelState = bridgeChannels[String(data.channel || '')];
        if (channelState) {
          for (var ci = 0; ci < channelState.apis.length; ci++) {
            var entry = channelState.apis[ci];
            for (var ch = 0; ch < entry.handlers.length; ch++) {
              try { entry.handlers[ch](data.data); } catch (e) {}
            }
            try {
              if (typeof entry.api.onmessage === 'function') entry.api.onmessage(data.data);
            } catch (e) {}
          }
        }
        return;
      }
      if (data.type === 'bf:chrome-action' && data.id) {
        for (var i = 0; i < chromeActionHandlers.length; i++) {
          try { chromeActionHandlers[i](String(data.id)); } catch (e) {}
        }
      }
      if (data.type === 'bf:chrome-close-request') {
        void handleChromeCloseRequest(data.requestId);
      }
      if (data.type === 'bf:fullscreen-state') {
        var next = data.fullscreen === true;
        if (next === chromeFullscreen) return;
        chromeFullscreen = next;
        for (var j = 0; j < chromeFullscreenHandlers.length; j++) {
          try { chromeFullscreenHandlers[j](chromeFullscreen); } catch (e) {}
        }
      }
    });
  }

  var bf = {
    app: { id: appId, appId: APP.appId || appId, name: APP.name || '', version: APP.version || '', api: APP.api || '/api/apps', mode: bridgeMode ? 'widget' : 'http', tunnels: tunnels },
    api: call,
    call: call,
    file: file,
    openFile: openFile,
    save: save,
    chrome: {
      available: !!(window.parent && window.parent !== window),
      setTitle: setChromeTitle,
      hideTitle: function () { setChromeTitleVisible(false); },
      showTitle: function () { setChromeTitleVisible(true); },
      isTitleVisible: function () { return chromeTitleVisible; },
      setTitleOverlay: setChromeTitleOverlay,
      isTitleOverlay: function () { return chromeTitleOverlay; },
      onInset: onChromeInset,
      setActions: setChromeActions,
      addAction: addChromeAction,
      removeAction: removeChromeAction,
      clearActions: clearChromeActions,
      onAction: onChromeAction,
      onBeforeClose: onChromeBeforeClose,
      enterFullscreen: function () { requestChromeFullscreen('enter'); },
      exitFullscreen: function () { requestChromeFullscreen('exit'); },
      toggleFullscreen: function () { requestChromeFullscreen('toggle'); },
      isFullscreen: function () { return chromeFullscreen; },
      onFullscreenChange: onChromeFullscreenChange
    },
    onPush: onPush,
    channel: channel,
    tunnel: tunnel,
    ready: ready,
    open: open,
    site: function (path) { return siteBase + String(path || '').replace(/^\//, ''); },
    theme: function () {
      var root = document.documentElement;
      if (root.classList.contains('dark')) return 'dark';
      if (root.classList.contains('ink')) return 'ink';
      return 'light';
    },
    setTheme: applyTheme,
    onTheme: function (handler) {
      if (typeof handler === 'function') {
        themeHandlers.push(handler);
        try { handler(bf.theme()); } catch (e) {}
      }
      return function () {
        var index = themeHandlers.indexOf(handler);
        if (index >= 0) themeHandlers.splice(index, 1);
      };
    }
  };

  window.bf = bf;
  window.BF = bf;
})();
