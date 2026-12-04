/* BrookFile 页面 SDK v1 */
(function () {
  'use strict';
  var APP = window.BF_APP || {};
  var appId = APP.id || APP.appId || '';
  var apiBase = (APP.api || '/api/apps') + '/' + appId;
  var siteBase = apiBase + '/site/' + (APP.revision ? 'v' + APP.revision + '/' : '');
  var tunnels = APP.tunnels || [];

  function fail(code, message) {
    var err = new Error(message || code || 'FAIL');
    err.fail_code = code || 'INTERNAL_ERROR';
    return err;
  }

  function call(method, params, options) {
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
        if (!data.success) throw fail(data.fail_code, data.message);
        return data.data === undefined ? null : data.data;
      });
    }).catch(function (err) {
      if (err && err.name === 'AbortError') throw fail('APP_TIMEOUT');
      throw err;
    }).finally(function () {
      if (timer) clearTimeout(timer);
    });
  }

  var pushHandlers = [];
  var pushSocket = null;
  var pushRetry = 0;
  var pushClosed = false;

  function ensurePush() {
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

  function channel(name) {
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

  function file(method, params) {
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
      if (query === 'dark' || query === 'light') return query;
      var saved = localStorage.getItem('theme');
      if (saved === 'dark' || saved === 'light') return saved;
      if (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches) return 'dark';
    } catch (e) {}
    return 'light';
  }

  function applyTheme(theme) {
    if (theme !== 'dark' && theme !== 'light') return;
    var root = document.documentElement;
    if (theme === 'dark') root.classList.add('dark');
    else root.classList.remove('dark');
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
    app: { id: appId, appId: APP.appId || appId, name: APP.name || '', version: APP.version || '', api: APP.api || '/api/apps', tunnels: tunnels },
    api: call,
    call: call,
    file: file,
    save: save,
    chrome: {
      available: !!(window.parent && window.parent !== window),
      setTitle: setChromeTitle,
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
      return document.documentElement.classList.contains('dark') ? 'dark' : 'light';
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
