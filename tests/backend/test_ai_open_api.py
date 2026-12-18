import io
import json
import time
import os
import sys
import base64
import socket
import struct
import subprocess
import requests
import tempfile
import threading
import zipfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from backend.test_utils import run_tests

from common import BASE_URL

CLIENT_NAME = 'pytest-client'
ICON_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>'
WS_BUFFERS = {}


def skill(token, path, payload=None, raw=False):
    import requests
    headers = {'Authorization': 'Bearer ' + token} if token else {}
    resp = requests.post(f'{BASE_URL}{path}', json=payload or {}, headers=headers, timeout=60)
    if raw:
        resp.raise_for_status()
        return resp
    data = resp.json()
    assert data.get('success'), data
    return data.get('data')


def _recv_exact(sock, size):
    data = WS_BUFFERS.pop(sock.fileno(), b'')
    while len(data) < size:
        chunk = sock.recv(size - len(data))
        if not chunk:
            raise EOFError('websocket closed')
        data += chunk
    if len(data) > size:
        WS_BUFFERS[sock.fileno()] = data[size:]
        data = data[:size]
    return data


def ws_connect(session, path, timeout=6, extra_headers=None):
    key = base64.b64encode(os.urandom(16)).decode()
    cookie = '; '.join(f'{k}={v}' for k, v in session.cookies.get_dict().items())
    headers = ''.join(f'{k}: {v}\r\n' for k, v in (extra_headers or {}).items())
    request = (
        f'GET {path} HTTP/1.1\r\n'
        'Host: 127.0.0.1:3000\r\n'
        'Upgrade: websocket\r\n'
        'Connection: Upgrade\r\n'
        f'Sec-WebSocket-Key: {key}\r\n'
        'Sec-WebSocket-Version: 13\r\n'
        f'Cookie: {cookie}\r\n'
        f'{headers}\r\n'
    )
    sock = socket.create_connection(('127.0.0.1', 3000), timeout=timeout)
    sock.sendall(request.encode())
    response = b''
    while b'\r\n\r\n' not in response:
        response += sock.recv(4096)
    head, _, rest = response.partition(b'\r\n\r\n')
    assert b'101' in head.split(b'\r\n')[0], response
    if rest:
        WS_BUFFERS[sock.fileno()] = rest
    return sock


def ws_send(sock, payload):
    data = json.dumps(payload).encode()
    mask = os.urandom(4)
    length = len(data)
    if length < 126:
        header = struct.pack('!BB', 0x81, 0x80 | length)
    elif length < 65536:
        header = struct.pack('!BBH', 0x81, 0x80 | 126, length)
    else:
        header = struct.pack('!BBQ', 0x81, 0x80 | 127, length)
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    sock.sendall(header + mask + masked)


def ws_recv(sock, timeout=6):
    sock.settimeout(timeout)
    while True:
        first, second = _recv_exact(sock, 2)
        opcode = first & 0x0F
        masked = second & 0x80
        length = second & 0x7F
        if length == 126:
            length = struct.unpack('!H', _recv_exact(sock, 2))[0]
        elif length == 127:
            length = struct.unpack('!Q', _recv_exact(sock, 8))[0]
        mask = _recv_exact(sock, 4) if masked else None
        payload = _recv_exact(sock, length)
        if mask:
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        if opcode == 0x9:
            continue
        if opcode == 0x8:
            raise EOFError('websocket closed')
        if opcode in (0x1, 0x2):
            return json.loads(payload.decode())


def test_ai_open(session, root_path):
    os.makedirs(os.path.join(root_path, 'docs'), exist_ok=True)
    os.makedirs(os.path.join(root_path, 'docs/ai-memory'), exist_ok=True)
    os.makedirs(os.path.join(root_path, 'memory-only'), exist_ok=True)

    print('--- 设置目录授权 ---')
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/access/get', json={})
    data = resp.json()['data']
    assert data['dirs'][0]['path'] == 'docs'
    assert data['memoryDir'] == 'docs/ai-memory'

    print('--- 根目录只读授权与错误定位 ---')
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': '/', 'permission': 'readonly'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text
    data = session.post(f'{BASE_URL}/api/ai/access/get', json={}).json()['data']
    assert data['dirs'] == [{'path': '/', 'permission': 'readonly'}], data
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'missing-folder', 'permission': 'all'}],
        'memory_dir': 'docs/ai-memory',
    })
    err = resp.json()
    assert err.get('fail_code') == 'PATH_NOT_FOUND' and err.get('field') == 'dirs' and err.get('path') == 'missing-folder', err
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'missing-memory',
    })
    err = resp.json()
    assert err.get('fail_code') == 'PATH_NOT_FOUND' and err.get('field') == 'memory_dir' and err.get('path') == 'missing-memory', err
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text

    print('--- 记忆目录独立于 AI 目录权限 ---')
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'memory-only',
    })
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/access/get', json={})
    assert resp.json()['data']['memoryDir'] == 'memory-only'
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text

    print('--- 设备码授权 ---')
    start = session.post(f'{BASE_URL}/api/skill/auth/start', json={'client_name': CLIENT_NAME})
    assert start.json().get('success'), start.text
    code = start.json()['data']['code']
    info = session.post(f'{BASE_URL}/api/ai/device/info', json={'code': code})
    assert info.json()['data']['clientName'] == CLIENT_NAME
    auth = session.post(f'{BASE_URL}/api/ai/device/authorize', json={
        'code': code,
        'client_name': CLIENT_NAME,
        'validity_days': 0,
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'memory-only',
    })
    assert auth.json().get('success'), auth.text
    poll = session.post(f'{BASE_URL}/api/skill/auth/poll', json={'code': code})
    assert poll.json()['data']['status'] == 'approved', poll.text
    token = poll.json()['data']['token']

    start_rejected = session.post(f'{BASE_URL}/api/skill/auth/start', json={'client_name': 'reject-me'})
    code_rejected = start_rejected.json()['data']['code']
    reject = session.post(f'{BASE_URL}/api/ai/device/authorize_reject', json={'code': code_rejected})
    assert reject.json().get('success'), reject.text
    poll = session.post(f'{BASE_URL}/api/skill/auth/poll', json={'code': code_rejected})
    assert poll.json().get('fail_code') == 'DEVICE_CODE_REJECTED', poll.text

    print('--- Skill 安装文档 ---')
    install = session.get(f'{BASE_URL}/ai/skill')
    assert install.status_code == 200
    assert install.headers['content-type'].startswith('text/markdown'), install.headers
    assert './SKILL.md' in install.text and './cli.py' in install.text
    assert '{base}' not in install.text
    assert 'APP.md' not in install.text
    package_doc = session.get(f'{BASE_URL}/ai/skill/SKILL.md')
    assert package_doc.status_code == 200 and package_doc.text.startswith('# 网盘 Skill')
    assert 'APP.md' not in package_doc.text
    assert 'python3 cli.py docs app' in package_doc.text
    app_doc = session.get(f'{BASE_URL}/api/skill/docs/app')
    assert app_doc.status_code == 200 and app_doc.text.startswith('# 应用运行时接口')
    assert 'app.json' in app_doc.text and 'bf.chrome' in app_doc.text
    cli = session.get(f'{BASE_URL}/ai/skill/cli.py')
    assert cli.status_code == 200 and cli.text.startswith('#!/usr/bin/env python3')
    assert 'skill.json' in cli.text and 'Path.home()' not in cli.text
    cli_version = cli.text.split('CLI_VERSION = "', 1)[1].split('"', 1)[0]

    print('--- Skill 文件接口 ---')
    roots = skill(token, '/api/skill/fs/roots')
    assert roots['roots'][0]['permission'] == 'all'
    headers = {'Authorization': 'Bearer ' + token}
    mismatched = requests.post(f'{BASE_URL}/api/skill/fs/roots', json={}, headers={**headers, 'X-BF-CLI-Version': '0'})
    mismatched_data = mismatched.json()
    assert mismatched_data.get('success') and mismatched_data.get('tips'), mismatched_data
    assert '/ai/skill/cli.py' in mismatched_data['tips'], mismatched_data
    assert mismatched.headers.get('X-BF-CLI-Update') == cli_version, mismatched.headers
    assert '/ai/skill/cli.py' in mismatched.headers.get('X-BF-CLI-Notice', ''), mismatched.headers
    matched = requests.post(f'{BASE_URL}/api/skill/fs/roots', json={}, headers={**headers, 'X-BF-CLI-Version': cli_version})
    matched_data = matched.json()
    assert matched_data.get('success') and 'tips' not in matched_data, matched_data
    assert 'X-BF-CLI-Update' not in matched.headers, matched.headers
    plain = requests.post(f'{BASE_URL}/api/skill/fs/roots', json={}, headers=headers)
    plain_data = plain.json()
    assert plain_data.get('success') and 'tips' in plain_data and '/ai/skill/cli.py' in plain_data['tips'], plain_data
    assert plain.headers.get('X-BF-CLI-Update') == cli_version, plain.headers

    skill(token, '/api/skill/fs/write', {'path': 'docs/a.txt', 'data': 'hello brookfile'})
    body = skill(token, '/api/skill/fs/read', {'path': 'docs/a.txt'}, raw=True).content.decode()
    assert body == 'hello brookfile', repr(body[:300])
    items = skill(token, '/api/skill/fs/list', {'path': 'docs'})['items']
    assert any(i['name'] == 'a.txt' for i in items)
    stat = skill(token, '/api/skill/fs/stat', {'path': 'docs/a.txt'})
    assert stat['size'] == len('hello brookfile')
    skill(token, '/api/skill/fs/rename', {'path': 'docs/a.txt', 'name': 'b.txt'})
    skill(token, '/api/skill/fs/mkdir', {'path': 'docs/sub'})
    skill(token, '/api/skill/fs/move', {'from': 'docs/b.txt', 'to': 'docs/sub'})
    found = skill(token, '/api/skill/fs/search', {'path': 'docs', 'keyword': 'b.txt'})['items']
    assert found and any(i['path'] == 'docs/sub/b.txt' for i in found)

    print('--- 根目录只读权限生效 ---')
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': '/', 'permission': 'readonly'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text
    roots = skill(token, '/api/skill/fs/roots')
    assert roots['roots'] == [{'path': '/', 'permission': 'readonly'}], roots
    body = skill(token, '/api/skill/fs/read', {'path': 'docs/sub/b.txt'}, raw=True).content.decode()
    assert body == 'hello brookfile', repr(body[:200])
    resp = session.post(f'{BASE_URL}/api/skill/fs/write', json={'path': 'docs/sub/blocked.txt', 'data': 'no'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'PERMISSION_DENIED', resp.text
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'docs/ai-memory',
    })
    assert resp.json().get('success'), resp.text

    big = 'x' * (600 * 1024)
    resp = session.post(f'{BASE_URL}/api/skill/fs/upload_start', json={'path': 'docs/big.txt', 'size': len(big)},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('success'), resp.text
    upload_id = resp.json()['data']['upload_id']
    import base64
    resp = session.post(f'{BASE_URL}/api/skill/fs/upload_chunk', json={
        'upload_id': upload_id, 'offset': 0,
        'data': base64.b64encode(big.encode()).decode(),
    }, headers={'Authorization': 'Bearer ' + token}, timeout=60)
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/skill/fs/upload_complete', json={'upload_id': upload_id},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('success'), resp.text
    assert skill(token, '/api/skill/fs/stat', {'path': 'docs/big.txt'})['size'] == len(big)

    skill(token, '/api/skill/fs/delete', {'paths': ['docs/sub/b.txt', 'docs/big.txt', 'docs/sub']})
    recycled = session.post(f'{BASE_URL}/api/recycle/list', json={}).json()['data']['items']
    assert any(item['original_path'].lstrip('/') == 'docs/sub/b.txt' for item in recycled), recycled

    print('--- 记忆 ---')
    skill(token, '/api/skill/memory/write', {'title': '偏好', 'content': '喜欢简洁', 'tags': ['style']})
    mem = skill(token, '/api/skill/memory/read', {'title': '偏好'})
    assert mem['content'] == '喜欢简洁', mem
    assert mem['chars'] == 4 and mem['limit'] == 10000 and mem['over_limit'] is False, mem
    listed = skill(token, '/api/skill/memory/list')
    assert any(item['title'] == '偏好' for item in listed['items'])
    resp = session.post(f'{BASE_URL}/api/skill/memory/write', json={'title': '偏好', 'content': '重复'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'MEMORY_TITLE_EXISTS', resp.text
    skill(token, '/api/skill/memory/edit', {'title': '偏好', 'content': '更喜欢简洁'})
    assert skill(token, '/api/skill/memory/read', {'title': '偏好'})['content'] == '更喜欢简洁'
    assert skill(token, '/api/skill/memory/search', {'keyword': '简洁'})['items']

    too_long = '字' * 10001
    resp = session.post(f'{BASE_URL}/api/skill/memory/edit', json={'title': '偏好', 'content': too_long},
                        headers={'Authorization': 'Bearer ' + token})
    body = resp.json()
    assert body.get('fail_code') == 'MEMORY_CONTENT_TOO_LARGE', body
    assert '10000' in body.get('detail', ''), body
    assert skill(token, '/api/skill/memory/read', {'title': '偏好'})['content'] == '更喜欢简洁'
    resp = session.post(f'{BASE_URL}/api/skill/memory/write', json={'title': '超长记忆', 'content': too_long},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'MEMORY_CONTENT_TOO_LARGE', resp.text
    assert not any(item['title'] == '超长记忆' for item in skill(token, '/api/skill/memory/list')['items'])

    print('--- 通知与活动 ---')
    skill(token, '/api/skill/notify', {'title': '任务完成', 'body': '测试消息', 'level': 'info'})
    notices = session.post(f'{BASE_URL}/api/ai/notices/list', json={'limit': 20, 'offset': 0}).json()['data']
    assert notices['items'] and notices['items'][0]['title'] == '任务完成'
    assert notices['unread'] >= 1
    session.post(f'{BASE_URL}/api/ai/notices/read_all', json={})

    for i in range(9):
        skill(token, '/api/skill/notify', {'title': '批量通知 %d' % i, 'body': 'x', 'level': 'info'})
    resp = session.post(f'{BASE_URL}/api/skill/notify', json={'title': '超限', 'body': 'x', 'level': 'info'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'NOTIFY_RATE_LIMITED', resp.text

    acts = session.post(f'{BASE_URL}/api/ai/activities/list', json={}).json()['data']
    assert acts['total'] >= 3
    assert any(a['action'] in ('upload','download') for a in acts['items'])

    print('--- 邮件与保留期设置 ---')
    resp = session.post(f'{BASE_URL}/api/ai/mail/user/save', json={'address': 'test@example.com', 'enabled': True})
    assert resp.json().get('success'), resp.text
    mail = session.post(f'{BASE_URL}/api/ai/mail/user/get', json={}).json()['data']
    assert mail['address'] == 'test@example.com' and mail['enabled'] is True, mail
    resp = session.post(f'{BASE_URL}/api/ai/mail/config/save', json={
        'sender': 'noreply@example.com', 'host': '127.0.0.1', 'port': 1,
        'security': 'none', 'account': 'noreply@example.com', 'password': 'x',
    })
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/mail/user/test', json={'address': ''})
    assert resp.json().get('fail_code') == 'MAIL_ADDRESS_EMPTY', resp.text
    resp = session.post(f'{BASE_URL}/api/ai/mail/user/test', json={'address': 'not-an-email'})
    assert resp.json().get('fail_code') == 'MAIL_ADDRESS_INVALID', resp.text
    resp = session.post(f'{BASE_URL}/api/ai/settings/save', json={'notice_retention_days': 45, 'activity_retention_days': 45})
    assert resp.json().get('success'), resp.text
    settings = session.post(f'{BASE_URL}/api/ai/settings/get', json={}).json()['data']
    assert settings['noticeRetentionDays'] == 45 and settings['activityRetentionDays'] == 45, settings

    print('--- 应用：提交 ---')
    package = io.BytesIO()
    with zipfile.ZipFile(package, 'w') as zf:
        zf.writestr('app.json', json.dumps({
            'api': 1,
            'name': 'Test App',
            'version': '1.0.0',
            'description': '测试应用',
            'icon': 'icon.svg',
            'form': 'static',
            'render': 'full',
            'dirs': [{'key': 'data', 'name': '数据目录'}],
            'entry': {'script': 'main.js', 'method': 'hello'},
            'page': 'index.html',
            'permissions': {'notify': True, 'push': True},
            'lifecycle': {'start': 'onStart', 'stop': 'onStop'},
            'background': {'script': 'background.js'},
            'timers': [{'name': 'tick', 'schedule': '* * * * * *', 'script': 'main.js', 'method': 'tick'}],
            'tunnels': [{'name': 'web', 'type': 'http'}, {'name': 'chat', 'type': 'ws'}],
            'cli': [{'name': 'ping', 'description': '测试 CLI 调用', 'input': '{}'}],
            'imports': ['schedule'],
        }, ensure_ascii=False))
        zf.writestr('meta.json', json.dumps({'app_id': 'test-app', 'client_name': CLIENT_NAME}))
        zf.writestr('icon.svg', ICON_SVG)
        zf.writestr('main.js', """
import { fs, log, push, apps } from 'bf';
export async function hello(payload) {
  const items = fs.list('data', '');
  return { echo: payload.name || '', count: items.length };
}
export function ping() { return { ok: true }; }
export function workday(payload) { return apps.call('schedule', 'workdayGet', payload || {}); }
export function callUndeclared() { return apps.call('notes', 'list', {}); }
export function callNotExported() { return apps.call('schedule', 'eventGet', { id: '' }); }
export function boom() { const e = new Error('boom'); e.code = 'E_CUSTOM'; throw e; }
export function onStart() { log.warn('lifecycle start'); return null; }
export function onStop() { log.warn('lifecycle stop'); return null; }
export function tick() { log.warn('timer tick'); push.send({ event: 'tick' }); return 1; }
""")
        zf.writestr('background.js', """
import { log } from 'bf';
export function init() { log.warn('background ready'); return null; }
export function pingBg() { return { ok: true }; }
""")
        zf.writestr('index.html', '<!doctype html><html><body><div id="app">test-app</div></body></html>')

    files = {'package': ('package.zip', package.getvalue(), 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/skill/app/submit', files=files,
                        headers={'Authorization': 'Bearer ' + token}, timeout=60)
    data = resp.json()
    assert data.get('success'), data
    assert data['data']['app_id'] == 'test-app'

    print('--- 应用：上架与运行 ---')
    admin = session.post(f'{BASE_URL}/api/ai/admin/apps/list', json={}).json()['data']['items']
    target = next(i for i in admin if i['id'] == 'test-app')
    assert target['status'] == 'pending'
    assert target['renderMode'] == 'fullscreen', target

    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/publish', json={'id': 'test-app'})
    assert resp.json().get('success'), resp.text
    binding_meta = session.post(f'{BASE_URL}/api/ai/apps/bindings/get', json={'id': 'test-app'}).json()
    assert binding_meta['data']['dirs'][0]['key'] == 'data'
    assert binding_meta['data']['dirs'][0]['required'] is True
    apps_before = session.post(f'{BASE_URL}/api/ai/apps/list', json={}).json()['data']['items']
    target_before = next(i for i in apps_before if i['id'] == 'test-app')
    assert target_before['dirReady'] is False
    resp = session.post(f'{BASE_URL}/api/ai/apps/bindings/save', json={
        'id': 'test-app', 'bindings': [{'dir_key': 'data', 'path': ''}],
    })
    assert resp.json().get('fail_code') in ('PARAM_INVALID', 'PATH_NOT_FOUND'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/apps/bindings/save', json={
        'id': 'test-app', 'bindings': [{'dir_key': 'data', 'path': 'docs'}],
    })
    assert resp.json().get('success'), resp.text
    os.makedirs(os.path.join(root_path, 'schedule'), exist_ok=True)
    resp = session.post(f'{BASE_URL}/api/ai/apps/bindings/save', json={
        'id': 'schedule', 'bindings': [{'dir_key': 'data', 'path': 'schedule'}],
    })
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/apps/enable', json={'id': 'schedule', 'enabled': True})
    assert resp.json().get('success'), resp.text

    print('--- 日程：CLI 管理 ---')
    cli_list = skill(token, '/api/skill/app/call', {
        'app_id': 'schedule', 'method': 'eventList',
        'payload': {'start': '2026-12-07', 'end': '2026-12-13'},
    })
    assert cli_list['success'] is True and isinstance(cli_list['items'], list), cli_list
    cli_saved = skill(token, '/api/skill/app/call', {
        'app_id': 'schedule', 'method': 'eventSave',
        'payload': {
            'title': 'CLI 对话日程', 'start': '2026-12-08 10:00', 'duration': 30,
            'all_day': False, 'repeat': 'none', 'reminder': 15,
            'location': '线上', 'description': '通过 app call 管理',
        },
    })
    assert cli_saved['success'] is True and cli_saved['id'], cli_saved
    cli_event = skill(token, '/api/skill/app/call', {
        'app_id': 'schedule', 'method': 'eventGet', 'payload': {'id': cli_saved['id']},
    })
    assert cli_event['event']['title'] == 'CLI 对话日程', cli_event
    cli_deleted = skill(token, '/api/skill/app/call', {
        'app_id': 'schedule', 'method': 'eventDelete', 'payload': {'id': cli_saved['id']},
    })
    assert cli_deleted['success'] is True, cli_deleted

    print('--- 云笔记：文件变化钩子 ---')
    os.makedirs(os.path.join(root_path, 'docs', 'hook-note'), exist_ok=True)
    with open(os.path.join(root_path, 'docs', 'hook-note', '.notebook.json'), 'w', encoding='utf-8') as f:
        json.dump({'name': '钩子笔记', 'description': ''}, f, ensure_ascii=False)
    resp = session.post(f'{BASE_URL}/api/ai/apps/bindings/save', json={
        'id': 'notes', 'bindings': [{'dir_key': 'notes', 'path': 'docs'}],
    })
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/apps/enable', json={'id': 'notes', 'enabled': True})
    assert resp.json().get('success'), resp.text
    opened = session.post(f'{BASE_URL}/api/apps/notes/notebookOpen', json={
        'path': 'hook-note', 'name': '钩子笔记', 'description': '', 'encrypted': False,
    }).json()
    assert opened.get('success'), opened
    time.sleep(2)

    def wait_note_hit(keyword, note_name):
        last = None
        for _ in range(30):
            last = session.post(f'{BASE_URL}/api/apps/notes/noteSearch', json={'keyword': keyword}).json()
            if last.get('success') and any(item.get('note_path') == note_name for item in last['data']['results']):
                return
            time.sleep(0.3)
        raise AssertionError((keyword, last))

    user_note = os.path.join(root_path, 'docs', 'hook-note', 'user-edit.md')
    with open(user_note, 'w', encoding='utf-8') as f:
        f.write('# 用户\n\n用户直接写入索引')
    wait_note_hit('用户直接写入索引', 'user-edit.md')

    skill(token, '/api/skill/fs/write', {'path': 'docs/hook-note/ai-edit.md', 'data': '# AI\n\nAI写入索引'})
    wait_note_hit('AI写入索引', 'ai-edit.md')

    print('--- 应用：列表 ---')
    listed_apps = skill(token, '/api/skill/app/list')['items']
    target = next(i for i in listed_apps if i['app_id'] == 'test-app')
    assert target['name'] == 'Test App'
    assert target['version'] == '1.0.0'
    assert target['enabled'] is False
    assert target['dir_ready'] is True
    assert any(d['key'] == 'data' and d['path'] == 'docs' for d in target['bound_dirs'])

    print('--- CLI 工作目录配置 ---')
    cli_path = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), 'backend', 'skill', 'cli.py')
    with tempfile.TemporaryDirectory(prefix='brookfile_cli_') as cli_home:
        config_dir = os.path.join(cli_home, '.brookfile')
        os.makedirs(config_dir)
        with open(os.path.join(config_dir, 'skill.json'), 'w', encoding='utf-8') as fh:
            json.dump({'server': BASE_URL, 'token': token, 'client_name': CLIENT_NAME}, fh)
        env = os.environ.copy()
        env['NO_PROXY'] = '127.0.0.1,localhost'
        env['no_proxy'] = '127.0.0.1,localhost'
        status_run = subprocess.run([sys.executable, cli_path, 'status'], cwd=cli_home, env=env, capture_output=True, text=True, timeout=30)
        assert status_run.returncode == 0, status_run.stderr
        list_run = subprocess.run([sys.executable, cli_path, 'app', 'list'], cwd=cli_home, env=env, capture_output=True, text=True, timeout=30)
        assert list_run.returncode == 0, list_run.stderr
        assert 'test-app' in list_run.stdout, list_run.stdout
        docs_run = subprocess.run([sys.executable, cli_path, 'docs', 'app'], cwd=cli_home, env=env, capture_output=True, text=True, timeout=30)
        assert docs_run.returncode == 0, docs_run.stderr
        assert docs_run.stdout.startswith('# 应用运行时接口'), docs_run.stdout[:200]

    call = session.post(f'{BASE_URL}/api/apps/test-app/hello', json={'name': 'brook'})
    data = call.json()
    assert data.get('success'), data
    assert data['data']['echo'] == 'brook'
    assert isinstance(data['data']['count'], int)

    call = session.post(f'{BASE_URL}/api/apps/test-app/ping', json={})
    assert call.json()['data']['ok'] is True

    call = session.post(f'{BASE_URL}/api/apps/test-app/boom', json={})
    assert call.json().get('success') is False
    assert call.json().get('fail_code') == 'E_CUSTOM', call.text

    print('--- 应用：应用间调用 ---')
    call = session.post(f'{BASE_URL}/api/apps/test-app/workday', json={'date': '2026-01-03'})
    payload = call.json()
    assert payload.get('success'), payload
    assert payload['data']['workday'] is False and payload['data']['weekend'] is True, payload
    call = session.post(f'{BASE_URL}/api/apps/test-app/callUndeclared', json={})
    assert call.json().get('fail_code') == 'APP_IMPORT_NOT_DECLARED', call.text
    call = session.post(f'{BASE_URL}/api/apps/test-app/callNotExported', json={})
    assert call.json().get('fail_code') == 'APP_EXPORT_NOT_FOUND', call.text

    print('--- 应用：CLI 调用 ---')
    call = session.post(f'{BASE_URL}/api/skill/app/call',
                        json={'app_id': 'test-app', 'method': 'ping', 'payload': {}},
                        headers={'Authorization': 'Bearer ' + token})
    assert call.json().get('fail_code') == 'APP_NOT_ENABLED', call.text

    logs = session.post(f'{BASE_URL}/api/ai/logs/list', json={'id': 'test-app'}).json()['data']
    assert logs['total'] >= 1
    assert any(log['level'] == 'error' for log in logs['items'])

    runner = session.post(f'{BASE_URL}/api/ai/apps/runner_info', json={'id': 'test-app'}).json()['data']
    assert runner['entryUrl'] == '/api/apps/test-app/site/v1/'

    page = session.get(f'{BASE_URL}/api/apps/test-app/site/')
    assert page.status_code == 200, page.status_code
    assert '/_appkit/' in page.text and 'bf.js' in page.text
    assert 'test-app' in page.text

    sdk = session.get(f'{BASE_URL}/_appkit/1/bf.js')
    assert sdk.status_code == 200 and 'window.bf' in sdk.text

    print('--- 应用：启用、生命周期、后台与定时任务 ---')
    resp = session.post(f'{BASE_URL}/api/ai/apps/enable', json={'id': 'test-app', 'enabled': True})
    assert resp.json().get('success'), resp.text
    call = session.post(f'{BASE_URL}/api/skill/app/call',
                        json={'app_id': 'test-app', 'method': 'ping', 'payload': {}},
                        headers={'Authorization': 'Bearer ' + token})
    assert call.json().get('success'), call.text
    assert call.json()['data']['ok'] is True
    call = session.post(f'{BASE_URL}/api/skill/app/call',
                        json={'app_id': 'test-app', 'method': 'boom', 'payload': {}},
                        headers={'Authorization': 'Bearer ' + token})
    assert call.json().get('fail_code') == 'APP_METHOD_INVALID', call.text
    time.sleep(2.5)
    logs = session.post(f'{BASE_URL}/api/ai/logs/list', json={'id': 'test-app', 'page_size': 200}).json()['data']
    sources = {log['source'] for log in logs['items']}
    assert 'lifecycle' in sources, sources
    assert 'background' in sources, sources
    assert 'timer' in sources, sources

    print('--- 应用：WebSocket push / channel ---')
    channel_a = ws_connect(session, '/api/apps/test-app/ws/room')
    peers = ws_recv(channel_a)
    assert peers['t'] == 'peers', peers
    channel_b = ws_connect(session, '/api/apps/test-app/ws/room')
    peers_b = ws_recv(channel_b)
    assert peers_b['t'] == 'peers', peers_b
    ws_send(channel_b, {'t': 'msg', 'data': {'hello': 'channel'}})
    message = ws_recv(channel_a)
    assert message['t'] == 'msg' and message['data']['hello'] == 'channel', message
    channel_a.close()
    channel_b.close()
    push_sock = ws_connect(session, '/api/apps/test-app/ws')
    pushed = ws_recv(push_sock, timeout=8)
    assert pushed['t'] == 'msg' and pushed['data'].get('event') == 'tick', pushed
    push_sock.close()

    print('--- 应用：HTTP 隧道 ---')
    tunnel_cli = ws_connect(
        session, '/api/skill/tunnel',
        extra_headers={'Authorization': 'Bearer ' + token},
    )
    ws_send(tunnel_cli, {'t': 'hello', 'app_id': 'test-app', 'name': 'web'})
    ready = ws_recv(tunnel_cli)
    assert ready['t'] == 'ready', ready
    result = {}

    def call_tunnel():
        result['resp'] = session.get(f'{BASE_URL}/api/apps/test-app/tunnel/web/hello')

    worker = threading.Thread(target=call_tunnel)
    worker.start()
    request_frame = ws_recv(tunnel_cli)
    assert request_frame['t'] == 'req', request_frame
    body = base64.b64encode('tunnel-pong'.encode()).decode()
    ws_send(tunnel_cli, {
        't': 'res', 'conn': request_frame['conn'], 'status': 200,
        'headers': {'content-type': 'text/plain'}, 'b': body,
    })
    worker.join(10)
    assert not worker.is_alive(), 'tunnel request timeout'
    assert result['resp'].status_code == 200, result['resp'].text
    assert result['resp'].text == 'tunnel-pong', result['resp'].text
    tunnel_cli.close()

    print('--- 应用：更新 ---')
    package = io.BytesIO()
    with zipfile.ZipFile(package, 'w') as zf:
        zf.writestr('app.json', json.dumps({
            'api': 1, 'name': 'Test App', 'version': '2.0.0', 'description': '更新版',
            'icon': 'icon.svg',
            'form': 'static', 'render': 'full',
            'dirs': [{'key': 'data', 'name': '数据目录'}],
            'entry': {'script': 'main.js', 'method': 'hello'},
            'page': 'index.html',
        }, ensure_ascii=False))
        zf.writestr('meta.json', json.dumps({'app_id': 'test-app'}))
        zf.writestr('icon.svg', ICON_SVG)
        zf.writestr('main.js', 'export function hello(p) { return { v: 2, echo: p.name || "" }; }\n')
        zf.writestr('index.html', '<html><body>v2</body></html>')
    files = {'package': ('package.zip', package.getvalue(), 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/skill/app/update', files=files,
                        headers={'Authorization': 'Bearer ' + token}, timeout=60)
    assert resp.json().get('success'), resp.text

    admin = session.post(f'{BASE_URL}/api/ai/admin/apps/list', json={}).json()['data']['items']
    target = next(i for i in admin if i['id'] == 'test-app')
    assert target['updatePending'] is True
    assert target['pendingVersion'] == '2.0.0'

    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/accept_update', json={'id': 'test-app'})
    assert resp.json().get('success'), resp.text
    call = session.post(f'{BASE_URL}/api/apps/test-app/hello', json={'name': 'v2'})
    assert call.json()['data']['v'] == 2

    package = io.BytesIO()
    with zipfile.ZipFile(package, 'w') as zf:
        zf.writestr('app.json', json.dumps({
            'api': 1, 'name': 'Test App', 'version': '3.0.0', 'form': 'static', 'render': 'full',
            'icon': 'icon.svg',
            'entry': {'script': 'main.js', 'method': 'hello'},
            'page': 'index.html',
        }, ensure_ascii=False))
        zf.writestr('meta.json', json.dumps({'app_id': 'test-app'}))
        zf.writestr('icon.svg', ICON_SVG)
        zf.writestr('main.js', 'export function hello(p) { return { v: 3 }; }\n')
        zf.writestr('index.html', '<html><body>v3</body></html>')
    files = {'package': ('package.zip', package.getvalue(), 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/skill/app/update', files=files,
                        headers={'Authorization': 'Bearer ' + token}, timeout=60)
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/reject_update', json={'id': 'test-app'})
    assert resp.json().get('success'), resp.text
    call = session.post(f'{BASE_URL}/api/apps/test-app/hello', json={})
    assert call.json()['data']['v'] == 2

    print('--- 应用：dev 自动生成全局调试目录 ---')
    resp = session.post(f'{BASE_URL}/api/ai/access/save', json={'dirs': [], 'memory_dir': None})
    assert resp.json().get('success'), resp.text
    package = io.BytesIO()
    with zipfile.ZipFile(package, 'w') as zf:
        zf.writestr('app.json', json.dumps({
            'api': 1, 'name': 'Dev Dir App', 'version': '1.0.0', 'form': 'static', 'render': 'full',
            'icon': 'icon.svg',
            'dirs': [{'key': 'data', 'name': '调试数据'}, {'key': 'cache', 'name': '缓存'}],
            'entry': {'script': 'main.js', 'method': 'hello'},
            'page': 'index.html',
        }, ensure_ascii=False))
        zf.writestr('meta.json', json.dumps({'app_id': 'dev-dir-test'}))
        zf.writestr('icon.svg', ICON_SVG)
        zf.writestr('main.js', "import { fs, dirs } from 'bf';\n"
                              "export function hello() { return { ok: true }; }\n"
                              "export function probe() {\n"
                              "  fs.write('data', 'probe.txt', 'debug-access');\n"
                              "  const text = fs.read('data', 'probe.txt');\n"
                              "  fs.remove('data', 'probe.txt');\n"
                              "  return { text, dir: dirs.path('data') };\n"
                              "}\n")
        zf.writestr('index.html', '<html><body>dev</body></html>')
    files = {'package': ('package.zip', package.getvalue(), 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/skill/app/submit', params={'dev': '1'}, files=files,
                        headers={'Authorization': 'Bearer ' + token}, timeout=60)
    data = resp.json()
    assert data.get('success') and data['data']['status'] == 'dev', data
    workdir = os.path.dirname(os.path.normpath(root_path))
    expected_root = os.path.join(workdir, 'dev-apps', 'dev-dir-test')
    expected = os.path.join(expected_root, 'data')
    expected_cache = os.path.join(expected_root, 'cache')
    assert os.path.isdir(expected) and os.listdir(expected) == [], expected
    assert os.path.isdir(expected_cache) and os.listdir(expected_cache) == [], expected_cache
    status = skill(token, '/api/skill/app/dev/status', {'app_id': 'dev-dir-test'})
    assert status['running'] is False, status
    assert 'missing_dirs' not in status, status
    assert os.path.normpath(status['dirs'][0]['path']) == os.path.normpath(expected), status
    assert os.path.normpath(status['dirs'][1]['path']) == os.path.normpath(expected_cache), status
    admin = session.post(f'{BASE_URL}/api/ai/admin/apps/list', json={}).json()['data']['items']
    dev_admin = next(i for i in admin if i['id'] == 'dev-dir-test')
    assert dev_admin['devName'] == 'Dev Dir App', dev_admin
    assert dev_admin['devRenderMode'] == 'fullscreen', dev_admin
    resp = session.post(f'{BASE_URL}/api/skill/app/dev/bind', json={'app_id': 'dev-dir-test', 'key': 'data', 'path': 'docs'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.status_code == 404 or '<html' in resp.text, resp.text
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/dev_open', json={'id': 'dev-dir-test'})
    assert resp.json().get('success'), resp.text
    status = skill(token, '/api/skill/app/dev/status', {'app_id': 'dev-dir-test'})
    assert status['running'] is True and status['available'] is True, status
    probe = session.post(f'{BASE_URL}/api/dev-apps/dev-dir-test/probe', json={}).json()
    assert probe.get('success'), probe
    assert probe['data']['text'] == 'debug-access', probe
    probe_dir = probe['data']['dir']
    if probe_dir.startswith('\\\\?\\'):
        probe_dir = probe_dir[4:]
    assert os.path.normpath(probe_dir) == os.path.normpath(expected), probe
    assert os.listdir(expected) == [], os.listdir(expected)
    persist_file = os.path.join(expected, 'persist.txt')
    with open(persist_file, 'w', encoding='utf-8') as f:
        f.write('keep-dev-data')
    assert not os.path.exists(os.path.join(root_path, 'dev-apps')), 'dev dirs must not live in user root'
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/dev_close', json={'id': 'dev-dir-test'})
    assert resp.json().get('success'), resp.text
    status = skill(token, '/api/skill/app/dev/status', {'app_id': 'dev-dir-test'})
    assert status['running'] is False, status
    resp = session.post(f'{BASE_URL}/api/skill/app/dev/resume', json={'app_id': 'dev-dir-test'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('success'), resp.text
    status = skill(token, '/api/skill/app/dev/status', {'app_id': 'dev-dir-test'})
    assert status['running'] is True and status['available'] is True, status
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/publish', json={'id': 'dev-dir-test'})
    assert resp.json().get('success'), resp.text
    assert os.path.isfile(persist_file), 'promotion must retain dev data'
    resp = session.post(f'{BASE_URL}/api/skill/app/dev/status', json={'app_id': 'dev-dir-test'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'DEV_SESSION_NOT_FOUND', resp.text

    package = io.BytesIO()
    with zipfile.ZipFile(package, 'w') as zf:
        zf.writestr('app.json', json.dumps({
            'api': 1, 'name': 'Dev Dir App', 'version': '1.1.0', 'form': 'static', 'render': 'full',
            'icon': 'icon.svg',
            'dirs': [{'key': 'data', 'name': '调试数据'}],
            'entry': {'script': 'main.js', 'method': 'hello'},
            'page': 'index.html',
        }, ensure_ascii=False))
        zf.writestr('meta.json', json.dumps({'app_id': 'dev-dir-test'}))
        zf.writestr('icon.svg', ICON_SVG)
        zf.writestr('main.js', "import { fs } from 'bf';\n"
                              "export function hello() { fs.write('data', 'x.txt', 'v11'); return { v: 11 }; }\n")
        zf.writestr('index.html', '<html><body>dev11</body></html>')
    files = {'package': ('package.zip', package.getvalue(), 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/skill/app/update', params={'dev': '1'}, files=files,
                        headers={'Authorization': 'Bearer ' + token}, timeout=60)
    data = resp.json()
    assert data.get('success') and data['data']['status'] == 'dev', data
    assert os.path.isdir(expected) and os.path.isfile(persist_file), expected
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/dev_open', json={'id': 'dev-dir-test'})
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/dev-apps/dev-dir-test/hello', json={})
    assert resp.json()['data']['v'] == 11, resp.text
    assert os.path.exists(os.path.join(expected, 'x.txt'))
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/accept_update', json={'id': 'dev-dir-test'})
    assert resp.json().get('success'), resp.text
    assert os.path.isfile(os.path.join(expected, 'x.txt')) and os.path.isfile(persist_file), 'accept update must retain dev data'
    resp = session.post(f'{BASE_URL}/api/skill/app/dev/status', json={'app_id': 'dev-dir-test'},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'DEV_SESSION_NOT_FOUND', resp.text
    skill(token, '/api/skill/app/dev/clean', {'app_id': 'dev-dir-test'})
    assert not os.path.exists(expected_root), 'dev clean must remove dev data'
    assert not os.path.exists(os.path.join(workdir, 'dev-apps'))
    print('dev 全局调试目录、自由开关、转正保留与主动清理通过')

    print('--- 断开连接 ---')
    resp = session.post(f'{BASE_URL}/api/skill/auth/logout', json={},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('success'), resp.text
    resp = session.post(f'{BASE_URL}/api/skill/fs/roots', json={},
                        headers={'Authorization': 'Bearer ' + token})
    assert resp.json().get('fail_code') == 'NOT_LOGGED_IN', resp.text

    conns = session.post(f'{BASE_URL}/api/ai/connections/list', json={}).json()['data']['items']
    assert conns == []

    print('--- 管理端导出/删除 ---')
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/export', json={'id': 'test-app'})
    assert resp.status_code == 200 and resp.headers['Content-Type'] == 'application/zip'
    exported = resp.content

    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/delete', json={'id': 'test-app'})
    assert resp.json().get('success'), resp.text

    print('--- 管理端导入 ---')
    files = {'package': ('package.zip', exported, 'application/zip')}
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/import', files=files, timeout=60)
    data = resp.json()
    assert data.get('success'), data
    assert data['data']['id'] == 'test-app', data
    resp = session.post(f'{BASE_URL}/api/ai/admin/apps/delete', json={'id': 'test-app'})
    assert resp.json().get('success'), resp.text


if __name__ == '__main__':
    run_tests(test_ai_open)
