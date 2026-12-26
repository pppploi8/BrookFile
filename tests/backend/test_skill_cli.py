import hashlib
import json
import os
import socket
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

import requests
import websocket
from websockets.sync.server import serve

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from backend.test_utils import run_tests

from common import BASE_URL, PROJECT_DIR

CLI_PATH = os.path.join(PROJECT_DIR, 'backend', 'skill', 'cli.py')
CLIENT_NAME = 'cli-test-client'
APP_ID = 'cli-test-app'
ICON_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>'


def free_port():
    sock = socket.socket()
    sock.bind(('127.0.0.1', 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


LARGE_CHUNK = bytes(range(256)) * 256
LARGE_SIZE = 20 * 1024 * 1024


class HttpUpstream(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith('/echo'):
            body = self.path.encode()
            content_type = 'text/plain'
        elif self.path == '/large':
            body = LARGE_CHUNK * (LARGE_SIZE // len(LARGE_CHUNK))
            content_type = 'application/octet-stream'
        else:
            body = b'cli-http-tunnel'
            content_type = 'text/plain'
        self.send_response(200)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        if self.path != '/upload':
            self.send_response(404)
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        remaining = int(self.headers.get('Content-Length') or 0)
        digest = hashlib.sha256()
        total = 0
        while remaining > 0:
            data = self.rfile.read(min(65536, remaining))
            if not data:
                break
            digest.update(data)
            total += len(data)
            remaining -= len(data)
        body = json.dumps({'length': total, 'sha256': digest.hexdigest()}).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def start_http_upstream():
    server = ThreadingHTTPServer(('127.0.0.1', 0), HttpUpstream)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, server.server_address[1]


def start_ws_upstream():
    port = free_port()
    server = serve(lambda conn: echo_ws(conn), '127.0.0.1', port)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, port


def echo_ws(conn):
    try:
        for message in conn:
            conn.send(message)
    except Exception:
        pass


def start_tcp_upstream():
    server = socket.socket()
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(('127.0.0.1', 0))
    server.listen(5)
    stopping = {'value': False}
    received = []

    def loop():
        while not stopping['value']:
            try:
                conn, _ = server.accept()
            except OSError:
                break
            threading.Thread(target=echo_tcp, args=(conn, received), daemon=True).start()

    threading.Thread(target=loop, daemon=True).start()
    return server, server.getsockname()[1], stopping, received


def echo_tcp(conn, received):
    try:
        while True:
            data = conn.recv(65536)
            if not data:
                break
            received.append(data)
            conn.sendall(data)
    except OSError:
        pass
    finally:
        conn.close()


def test_skill_cli(session, root_path):
    workdir = os.path.dirname(root_path)
    cli_home = os.path.join(workdir, 'cli-home')
    os.makedirs(cli_home)
    os.makedirs(os.path.join(root_path, 'docs', 'memory'))

    env = os.environ.copy()
    env['NO_PROXY'] = '127.0.0.1,localhost'
    env['no_proxy'] = '127.0.0.1,localhost'
    env['PYTHONIOENCODING'] = 'utf-8'

    def run_cli(*args, check=True, timeout=60, input_text=None):
        result = subprocess.run(
            [sys.executable, '-u', CLI_PATH, *args],
            cwd=cli_home,
            env=env,
            capture_output=True,
            text=True,
            encoding='utf-8',
            input=input_text,
            timeout=timeout,
        )
        if check:
            assert result.returncode == 0, '%s\n%s' % (result.stdout, result.stderr)
        return result

    print('--- CLI auth ---')
    proc = subprocess.Popen(
        [sys.executable, '-u', CLI_PATH, 'auth', '--server', BASE_URL, '--client-name', CLIENT_NAME],
        cwd=cli_home,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding='utf-8',
    )
    line = proc.stdout.readline()
    assert line.startswith('授权地址：'), line
    verify_url = line.split('：', 1)[1].strip()
    code = parse_qs(urlparse(verify_url).query).get('code', [None])[0]
    assert code, verify_url
    access = session.post(f'{BASE_URL}/api/ai/access/save', json={
        'dirs': [{'path': 'docs', 'permission': 'all'}],
        'memory_dir': 'docs/memory',
    })
    assert access.json().get('success'), access.text
    approve = session.post(f'{BASE_URL}/api/ai/device/authorize', json={
        'code': code,
        'client_name': CLIENT_NAME,
        'validity_days': 0,
    })
    assert approve.json().get('success'), approve.text
    out, err = proc.communicate(timeout=30)
    assert proc.returncode == 0, err
    assert '授权完成' in out, out
    config_file = os.path.join(cli_home, '.brookfile', 'skill.json')
    assert os.path.exists(config_file), config_file
    token = json.load(open(config_file, encoding='utf-8'))['token']

    print('--- CLI status / roots ---')
    assert '网盘：' in run_cli('status').stdout
    assert 'docs' in run_cli('roots').stdout
    old_source = open(CLI_PATH, encoding='utf-8').read()
    version_line = next(line for line in old_source.splitlines() if line.startswith('CLI_VERSION = '))
    old_cli = os.path.join(cli_home, 'old_cli.py')
    open(old_cli, 'w', encoding='utf-8').write(old_source.replace(version_line, 'CLI_VERSION = "0"', 1))
    old_result = subprocess.run(
        [sys.executable, '-u', old_cli, 'status'],
        cwd=cli_home,
        env=env,
        capture_output=True,
        text=True,
        encoding='utf-8',
        timeout=60,
    )
    assert old_result.returncode == 0, old_result.stderr
    assert '网盘：' in old_result.stdout, old_result.stdout
    assert 'CLI 脚本有更新' in old_result.stdout and '/ai/skill/cli.py' in old_result.stdout, old_result.stdout

    print('--- CLI 文件 ---')
    run_cli('mkdir', '/docs/sub')
    run_cli('write', '/docs/a.txt', input_text='hello cli')
    assert run_cli('read', '/docs/a.txt').stdout == 'hello cli'
    local_read = os.path.join(cli_home, 'read.txt')
    run_cli('read', '/docs/a.txt', '--output', local_read)
    assert open(local_read, encoding='utf-8').read() == 'hello cli'
    assert 'a.txt' in run_cli('list', '/docs').stdout
    items = json.loads(run_cli('list', '/docs', '--json').stdout)
    assert any(item['name'] == 'a.txt' for item in items)

    big_local = os.path.join(cli_home, 'big.bin')
    big_bytes = os.urandom(600 * 1024)
    open(big_local, 'wb').write(big_bytes)
    run_cli('write', '/docs/big.bin', '--file', big_local, timeout=120)
    big_read = os.path.join(cli_home, 'big-read.bin')
    run_cli('read', '/docs/big.bin', '--output', big_read)
    assert open(big_read, 'rb').read() == big_bytes

    run_cli('rename', '/docs/a.txt', 'b.txt')
    run_cli('move', '/docs/b.txt', '/docs/sub')
    assert 'b.txt' in run_cli('search', 'b.txt', '--path', '/docs').stdout
    run_cli('delete', '/docs/sub/b.txt', '/docs/big.bin')

    print('--- CLI 记忆 ---')
    memory_file = os.path.join(cli_home, 'memory-content.txt')

    def write_memory_file(text):
        with open(memory_file, 'w', encoding='utf-8', newline='') as fh:
            fh.write(text)

    write_memory_file('喜欢简洁')
    run_cli('memory', 'write', '--title', '偏好', '--file', memory_file, '--tags', 'style')
    assert '偏好' in run_cli('memory', 'list').stdout
    assert '喜欢简洁' in run_cli('memory', 'read', '--title', '偏好').stdout

    tricky = '第一行 type:"支出" \\ 结尾\n第二行 emoji 😀\n第三行 "引号"'
    write_memory_file(tricky)
    edit_out = run_cli('memory', 'edit', '--title', '偏好', '--file', memory_file).stdout
    assert '字符' in edit_out, edit_out
    assert tricky in run_cli('memory', 'read', '--title', '偏好').stdout
    assert '偏好' in run_cli('memory', 'search', '--keyword', '支出').stdout

    rejected = run_cli('memory', 'write', '--title', '旧接口', '--content', '不应写入', check=False)
    assert rejected.returncode != 0 and '--file' in rejected.stderr, rejected.stderr
    extra = run_cli('memory', 'write', '--title', '多余参数', '--file', memory_file, '残片', check=False)
    assert extra.returncode != 0 and 'unrecognized arguments' in extra.stderr, extra.stderr

    write_memory_file('保留内容')
    run_cli('memory', 'write', '--title', '长度校验', '--file', memory_file)
    write_memory_file('字' * 10001)
    too_long = run_cli('memory', 'edit', '--title', '长度校验', '--file', memory_file, check=False)
    assert too_long.returncode != 0 and '内容过长' in too_long.stderr, too_long.stderr
    assert '保留内容' in run_cli('memory', 'read', '--title', '长度校验').stdout

    run_cli('memory', 'delete', '--title', '偏好')
    run_cli('memory', 'delete', '--title', '长度校验')
    assert '偏好' not in run_cli('memory', 'list').stdout

    print('--- CLI 通知 / 文档 ---')
    assert '消息已发送' in run_cli('notify', '--title', 'CLI 通知', '--body', '测试', '--level', 'info').stdout
    notices = session.post(f'{BASE_URL}/api/ai/notices/list', json={'limit': 20, 'offset': 0}).json()['data']['items']
    assert any(item['title'] == 'CLI 通知' for item in notices)
    assert run_cli('docs').stdout.startswith('# BrookFile Skill 安装文档')
    assert run_cli('docs', 'skill').stdout.startswith('# 网盘 Skill')
    assert run_cli('docs', 'app').stdout.startswith('# 应用运行时接口')

    print('--- CLI 应用 ---')
    app_src = os.path.join(cli_home, 'app-src')
    os.makedirs(app_src)
    manifest = {
        'api': 1,
        'name': 'CLI Test App',
        'version': '1.0.0',
        'description': 'CLI 测试应用',
        'icon': 'icon.svg',
        'form': 'static',
        'render': 'embedded',
        'page': 'index.html',
        'entry': {'script': 'main.js', 'method': 'hello'},
        'dirs': [{'key': 'data', 'name': '数据目录'}],
        'tunnels': [
            {'name': 'http_node', 'type': 'http'},
            {'name': 'ws_node', 'type': 'ws'},
            {'name': 'tcp_node', 'type': 'tcp'},
        ],
    }
    json.dump(manifest, open(os.path.join(app_src, 'app.json'), 'w', encoding='utf-8'), ensure_ascii=False)
    json.dump({'app_id': APP_ID, 'client_name': CLIENT_NAME}, open(os.path.join(app_src, 'meta.json'), 'w', encoding='utf-8'))
    open(os.path.join(app_src, 'main.js'), 'w', encoding='utf-8').write(
        'import { log } from "bf";\n'
        'export function hello(payload) { log.warn("cli-hello"); return { echo: payload.name || "", v: 1 }; }\n'
    )
    open(os.path.join(app_src, 'index.html'), 'w', encoding='utf-8').write('<html><body>cli app</body></html>')
    open(os.path.join(app_src, 'icon.svg'), 'w', encoding='utf-8').write(ICON_SVG)

    assert APP_ID in run_cli('app', 'submit', app_src).stdout
    assert session.post(f'{BASE_URL}/api/ai/admin/apps/publish', json={'id': APP_ID}).json().get('success')
    assert session.post(f'{BASE_URL}/api/ai/apps/bindings/save', json={
        'id': APP_ID, 'bindings': [{'dir_key': 'data', 'path': 'docs'}],
    }).json().get('success')

    assert APP_ID in run_cli('app', 'list').stdout
    listed = json.loads(run_cli('app', 'list', '--json').stdout)['items']
    target = next(item for item in listed if item['app_id'] == APP_ID)
    assert target['dir_ready'] is True
    status = json.loads(run_cli('app', 'status', APP_ID).stdout)
    assert status['status'] == 'active' and status['version'] == '1.0.0'

    call = session.post(f'{BASE_URL}/api/apps/{APP_ID}/hello', json={'name': 'cli'})
    assert call.json().get('success'), call.text
    logs = run_cli('app', 'logs', APP_ID).stdout
    assert 'cli-hello' in logs, logs

    print('--- CLI 通道 ---')
    http_server, http_port = start_http_upstream()
    tunnel_proc = subprocess.Popen(
        [sys.executable, '-u', CLI_PATH, 'tunnel', '--app', APP_ID, '--name', 'http_node', '--type', 'http',
         '--upstream', f'http://127.0.0.1:{http_port}'],
        cwd=cli_home, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding='utf-8',
    )
    wait_tunnel_online(session, token, tunnel_proc, 'http_node')
    resp = session.get(f'{BASE_URL}/api/apps/{APP_ID}/tunnel/http_node/hello')
    assert resp.text == 'cli-http-tunnel', resp.text
    resp = session.get(f'{BASE_URL}/api/apps/{APP_ID}/tunnel/http_node/echo?a=1&b=2')
    assert resp.text == '/echo?a=1&b=2', resp.text
    expected_hash = hashlib.sha256(LARGE_CHUNK * (LARGE_SIZE // len(LARGE_CHUNK))).hexdigest()
    resp = session.get(f'{BASE_URL}/api/apps/{APP_ID}/tunnel/http_node/large', timeout=60)
    assert len(resp.content) == LARGE_SIZE, len(resp.content)
    assert hashlib.sha256(resp.content).hexdigest() == expected_hash
    upload_body = LARGE_CHUNK * (LARGE_SIZE // len(LARGE_CHUNK))
    resp = session.post(f'{BASE_URL}/api/apps/{APP_ID}/tunnel/http_node/upload', data=upload_body, timeout=60)
    assert resp.json() == {'length': LARGE_SIZE, 'sha256': expected_hash}, resp.text
    stop_process(tunnel_proc)
    http_server.shutdown()

    ws_server, ws_port = start_ws_upstream()
    direct = websocket.create_connection(f'ws://127.0.0.1:{ws_port}', timeout=5)
    direct.send('direct')
    assert direct.recv() == 'direct'
    direct.close()
    tunnel_proc = subprocess.Popen(
        [sys.executable, '-u', CLI_PATH, 'tunnel', '--app', APP_ID, '--name', 'ws_node', '--type', 'ws',
         '--upstream', f'ws://127.0.0.1:{ws_port}'],
        cwd=cli_home, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding='utf-8',
    )
    wait_tunnel_online(session, token, tunnel_proc, 'ws_node')
    ws = websocket.create_connection(
        f'ws://127.0.0.1:3000/api/apps/{APP_ID}/tunnel/ws_node',
        header=[cookie_header(session)],
        timeout=25,
    )
    ws.send(json.dumps({'t': 'msg', 'data': 'cli-ws'}))
    raw = ws.recv()
    assert raw, 'empty WS tunnel frame'
    frame = json.loads(raw)
    assert frame.get('s') == 'cli-ws' or frame.get('data') == 'cli-ws', frame
    ws.close()
    stop_process(tunnel_proc)
    ws_server.shutdown()

    tcp_server, tcp_port, tcp_stopping, tcp_received = start_tcp_upstream()
    tunnel_proc = subprocess.Popen(
        [sys.executable, '-u', CLI_PATH, 'tunnel', '--app', APP_ID, '--name', 'tcp_node', '--type', 'tcp',
         '--target', f'127.0.0.1:{tcp_port}'],
        cwd=cli_home, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding='utf-8',
    )
    wait_tunnel_online(session, token, tunnel_proc, 'tcp_node')
    ws = websocket.create_connection(
        f'ws://127.0.0.1:3000/api/apps/{APP_ID}/tunnel/tcp_node',
        header=[cookie_header(session)],
        timeout=10,
    )
    ws.send_binary(b'cli-tcp')
    time.sleep(1)
    assert tcp_received == [b'cli-tcp'], tcp_received
    echoed = ws.recv()
    assert isinstance(echoed, bytes) and echoed == b'cli-tcp', echoed
    ws.close()
    stop_process(tunnel_proc)
    tcp_stopping['value'] = True
    tcp_server.close()

    print('--- CLI 应用更新 / 源码 ---')
    app_v2 = os.path.join(cli_home, 'app-v2')
    os.makedirs(app_v2)
    manifest['version'] = '1.1.0'
    json.dump(manifest, open(os.path.join(app_v2, 'app.json'), 'w', encoding='utf-8'), ensure_ascii=False)
    open(os.path.join(app_v2, 'main.js'), 'w', encoding='utf-8').write(
        'import { log } from "bf";\n'
        'export function hello(payload) { log.warn("cli-hello-v2"); return { v: 2 }; }\n'
    )
    open(os.path.join(app_v2, 'index.html'), 'w', encoding='utf-8').write('<html><body>v2</body></html>')
    open(os.path.join(app_v2, 'icon.svg'), 'w', encoding='utf-8').write(ICON_SVG)
    assert '已提交更新' in run_cli('app', 'update', APP_ID, app_v2).stdout
    status = json.loads(run_cli('app', 'status', APP_ID).stdout)
    assert status['update_pending'] is True
    assert session.post(f'{BASE_URL}/api/ai/admin/apps/accept_update', json={'id': APP_ID}).json().get('success')
    assert session.post(f'{BASE_URL}/api/apps/{APP_ID}/hello', json={}).json()['data']['v'] == 2

    source_dir = os.path.join(cli_home, 'source')
    run_cli('app', 'source', APP_ID, '--output', source_dir)
    assert os.path.exists(os.path.join(source_dir, 'app.json'))
    assert os.path.exists(os.path.join(source_dir, 'main.js'))

    logs = run_cli('app', 'logs', APP_ID).stdout
    assert 'cli-hello-v2' in logs, logs

    print('--- CLI 撤销授权 ---')
    assert '已撤销' in run_cli('revoke').stdout
    assert run_cli('status', check=False).returncode != 0


def cookie_header(session):
    return 'Cookie: ' + '; '.join('%s=%s' % (key, value) for key, value in session.cookies.get_dict().items())


def wait_tunnel_online(session, token, proc, name):
    deadline = time.time() + 20
    while time.time() < deadline:
        if proc.poll() is not None:
            out, err = proc.communicate()
            raise AssertionError('tunnel exited: %s\n%s' % (out, err))
        resp = requests.post(f'{BASE_URL}/api/skill/app/status', json={'app_id': APP_ID},
                             headers={'Authorization': 'Bearer ' + token}, timeout=5)
        data = resp.json().get('data') or {}
        tunnels = data.get('tunnels') or []
        if any(item['name'] == name and item['online'] for item in tunnels):
            return
        time.sleep(0.3)
    raise AssertionError('tunnel not online: ' + name)


def stop_process(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


if __name__ == '__main__':
    run_tests(test_skill_cli)
