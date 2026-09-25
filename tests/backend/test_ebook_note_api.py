import base64
import json
import os
import struct
import time
import urllib.parse
import uuid
import zlib

import requests
import websocket

from test_utils import run_tests, BASE_URL

WS_URL = 'ws://127.0.0.1:3000/ws/note'

NOTE_LIST = f'{BASE_URL}/api/ebook/note/list'
NOTE_READ = f'{BASE_URL}/api/ebook/note/read'
NOTE_CREATE = f'{BASE_URL}/api/ebook/note/create'
NOTE_RENAME = f'{BASE_URL}/api/ebook/note/rename'
NOTE_DELETE = f'{BASE_URL}/api/ebook/note/delete'
ASSET_UPLOAD = f'{BASE_URL}/api/ebook/note/asset/upload'
ASSET_GET = f'{BASE_URL}/api/ebook/note/asset'


def _png(color):
    """生成一张 1x1 的合法 PNG，用于上传截图"""
    w = h = 1
    r, g, b = color
    raw = bytes([0, r, g, b])

    def chunk(typ, data):
        body = typ + data
        return struct.pack('>I', len(data)) + body + struct.pack('>I', zlib.crc32(body) & 0xffffffff)

    return (b'\x89PNG\r\n\x1a\n'
            + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw))
            + chunk(b'IEND', b''))


def _add_book(session, root_path, ebook_path):
    """放一个最小 TXT 并加入书架，等扫描结束后返回 book_id"""
    ebook_dir = os.path.join(root_path, ebook_path)
    os.makedirs(ebook_dir, exist_ok=True)
    with open(os.path.join(ebook_dir, 'sample.txt'), 'w', encoding='utf-8') as f:
        f.write('第一章\nhello world\n第二章\nmore text\n')
    resp = session.post(f'{BASE_URL}/api/ebook/shelf/add',
                        json={'items': [{'path': f'{ebook_path}/sample.txt'}]}).json()
    assert resp['success'] is True and len(resp['added']) == 1, f'加入书架失败: {resp}'
    book_id = resp['added'][0]['id']
    batch = resp.get('batch_id')
    if batch:
        for _ in range(60):
            prog = session.post(f'{BASE_URL}/api/ebook/scan/progress', json={'batch_id': batch}).json()
            if not prog.get('is_running'):
                break
            time.sleep(0.5)
    return book_id


def _create(session, book_id, name):
    return session.post(NOTE_CREATE, json={'book_id': book_id, 'name': name}).json()


def _list(session, book_id):
    return session.post(NOTE_LIST, json={'book_id': book_id}).json()


def _read(session, book_id, name):
    return session.post(NOTE_READ, json={'book_id': book_id, 'name': name}).json()


def _rename(session, book_id, name, new_name):
    return session.post(NOTE_RENAME,
                        json={'book_id': book_id, 'name': name, 'new_name': new_name}).json()


def _delete(session, book_id, name):
    return session.post(NOTE_DELETE, json={'book_id': book_id, 'name': name}).json()


def _note_path(root_path, ebook_path, book_id, name):
    return os.path.join(root_path, ebook_path, 'notes', book_id, name)


def _asset_path(root_path, ebook_path, book_id, name):
    return _note_path(root_path, ebook_path, book_id, os.path.join('assets', name))


def _ws_connect(session, **params):
    """按会话 Cookie 建立笔记 WebSocket 连接（参数自动 URL 编码，中文名不能裸拼进请求行）"""
    cookie = '; '.join(f'{c.name}={c.value}' for c in session.cookies)
    query = urllib.parse.urlencode(params)
    return websocket.create_connection(f'{WS_URL}?{query}', header=[f'Cookie: {cookie}'], timeout=5)


def _ws_snapshot(ws, text, yjs_state=b'\x00\x01bf-test-state'):
    """客户端 → 服务端 0x01：Yjs 快照 + 纯文本，服务端据此写 .yjs 与 .md"""
    payload = json.dumps({
        'yjs_state': base64.b64encode(yjs_state).decode(),
        'text': text,
    }).encode()
    ws.send_binary(b'\x01' + payload)


def _ws_write(session, text, **params):
    """连上去写一次正文并落盘"""
    ws = _ws_connect(session, **params)
    try:
        _ws_snapshot(ws, text)
        time.sleep(0.4)
    finally:
        ws.close()


def test_ebook_note_api(session, root_path):
    # --- 0. 配置电子书目录并放入一本书 ---
    ebook_path = 'ebook_data'
    os.makedirs(os.path.join(root_path, ebook_path), exist_ok=True)
    assert session.post(f'{BASE_URL}/api/user/set_ebook_path',
                        json={'ebook_path': ebook_path}).json()['success'] is True
    book_id = _add_book(session, root_path, ebook_path)
    notes_dir = os.path.join(root_path, ebook_path, 'notes', book_id)

    # --- 1. 还没有笔记：列表成功且为空（不是报错），也不该顺手建目录 ---
    data = _list(session, book_id)
    assert data['success'] is True
    assert data['notes'] == []
    assert not os.path.exists(notes_dir), '仅列列表不应建目录'

    # --- 2. 非法名一律拒绝 ---
    for bad in ['', '   ', 'a/b', 'a\\b', 'a:b', 'a*b', 'a?b', 'a"b', 'a<b', 'a>b', 'a|b',
                ' 前导空格', '尾随空格 ', '.隐藏', '尾点.', '.md', '字' * 81]:
        resp = _create(session, book_id, bad)
        assert resp['success'] is False, f'非法名未被拒: {bad!r}'
        assert resp['fail_code'] == 'INVALID_NOTE_NAME', f'{bad!r} 返回 {resp}'

    # --- 3. 新建：返回带 .md 的文件名，空文件已落盘；重名不静默加后缀 ---
    resp = _create(session, book_id, '人物关系')
    assert resp['success'] is True and resp['name'] == '人物关系.md', resp
    note_file = _note_path(root_path, ebook_path, book_id, '人物关系.md')
    assert os.path.exists(note_file), '笔记文件未创建'
    assert os.path.getsize(note_file) == 0
    assert _create(session, book_id, '人物关系')['fail_code'] == 'NOTE_ALREADY_EXISTS'
    assert _create(session, book_id, '人物关系.md')['fail_code'] == 'NOTE_ALREADY_EXISTS'
    # 80 字符整（含 .md 后 83）是上限，可以用
    assert _create(session, book_id, '字' * 80)['success'] is True

    # --- 4. 列表：标题去 .md、按 mtime 倒序、忽略 .yjs 与其它扩展名 ---
    time.sleep(0.05)
    assert _create(session, book_id, '2026-09-24 09-30')['success'] is True
    data = _list(session, book_id)
    names = [n['name'] for n in data['notes']]
    assert names[0] == '2026-09-24 09-30.md', f'未按 mtime 倒序: {names}'
    item = next(n for n in data['notes'] if n['name'] == '人物关系.md')
    assert item['title'] == '人物关系'
    assert isinstance(item['updated_at'], int) and item['updated_at'] > 0
    assert item['size'] == 0
    with open(_note_path(root_path, ebook_path, book_id, '人物关系.yjs'), 'wb') as f:
        f.write(b'fake')
    with open(_note_path(root_path, ebook_path, book_id, 'readme.txt'), 'w', encoding='utf-8') as f:
        f.write('x')
    names = [n['name'] for n in _list(session, book_id)['notes']]
    assert '人物关系.yjs' not in names and 'readme.txt' not in names

    # --- 5. 读取 ---
    assert _read(session, book_id, '人物关系.md')['content'] == ''
    assert _read(session, book_id, '人物关系')['success'] is True, '读接口应容忍省略 .md'
    assert _read(session, book_id, '不存在.md')['fail_code'] == 'NOTE_NOT_FOUND'
    assert _read(session, book_id, 'a/b')['fail_code'] == 'INVALID_NOTE_NAME'

    # --- 6. 实时同步：0x00 增量在房间内转发，0x01 快照落 .md/.yjs ---
    ws_a = _ws_connect(session, book_id=book_id, name='人物关系.md')
    ws_b = _ws_connect(session, book_id=book_id, name='人物关系.md')
    try:
        # 连上先各收一帧已存储的 yjs 快照（上一段写进去的 fake），再测增量转发
        assert ws_a.recv() == b'\x00fake'
        assert ws_b.recv() == b'\x00fake'
        ws_a.send_binary(b'\x00hello-update')
        relayed = ws_b.recv()
        assert relayed == b'\x00hello-update', f'增量未按原样转发: {relayed!r}'
        # 发送方不应收到自己的增量回声
        ws_a.settimeout(0.5)
        try:
            echo = ws_a.recv()
            raise AssertionError(f'发送方收到了自己的回声: {echo!r}')
        except websocket.WebSocketTimeoutException:
            pass

        content = '# 人物关系\n\n- 罗辑 → 庄颜\n'
        _ws_snapshot(ws_a, content)
        for _ in range(20):
            if os.path.exists(note_file) and os.path.getsize(note_file) > 0:
                break
            time.sleep(0.1)
        with open(note_file, 'r', encoding='utf-8') as f:
            assert f.read() == content, '快照未写入 .md'
        assert os.path.getsize(_note_path(root_path, ebook_path, book_id, '人物关系.yjs')) > 0, \
            '快照未写入 .yjs'
        assert _read(session, book_id, '人物关系.md')['content'] == content
        assert [n['name'] for n in _list(session, book_id)['notes']].count('人物关系.md') == 1
    finally:
        ws_a.close()
        ws_b.close()

    # 新连接应收到已存储的 yjs 快照（0x00 帧）
    ws_c = _ws_connect(session, book_id=book_id, name='人物关系.md')
    try:
        first = ws_c.recv()
        assert isinstance(first, bytes) and first[:1] == b'\x00', f'首帧不是快照: {first!r}'
    finally:
        ws_c.close()

    # 参数校验与越界：握手即被拒
    for params, why in [
        ({'book_id': book_id}, '缺少 name'),
        ({'name': '人物关系.md'}, '缺少 book_id'),
        ({'book_id': '..', 'name': '人物关系.md'}, 'book_id 含路径成分'),
        ({'book_id': book_id, 'name': '../x'}, 'name 含路径成分'),
        ({'book_id': str(uuid.uuid4()), 'name': '人物关系.md'}, '书不存在'),
    ]:
        try:
            _ws_connect(session, **params).close()
            raise AssertionError(f'非法 WebSocket 请求未被拒: {why}')
        except websocket.WebSocketBadStatusException:
            pass

    # --- 7. 重命名：.md 与 .yjs 同步改名，内容不变 ---
    resp = _rename(session, book_id, '人物关系.md', '人物')
    assert resp['success'] is True and resp['name'] == '人物.md', resp
    assert os.path.exists(_note_path(root_path, ebook_path, book_id, '人物.md'))
    assert not os.path.exists(note_file)
    assert os.path.exists(_note_path(root_path, ebook_path, book_id, '人物.yjs')), '快照未跟随改名'
    assert not os.path.exists(_note_path(root_path, ebook_path, book_id, '人物关系.yjs'))
    assert _read(session, book_id, '人物.md')['content'] == content, '改名后内容应保持不变'
    assert _rename(session, book_id, '人物.md', '2026-09-24 09-30')['fail_code'] == 'NOTE_ALREADY_EXISTS'
    assert _rename(session, book_id, '不存在.md', 'x')['fail_code'] == 'NOTE_NOT_FOUND'
    assert _rename(session, book_id, '人物.md', 'a/b')['fail_code'] == 'INVALID_NOTE_NAME'
    assert _rename(session, book_id, '人物.md', '人物.md')['success'] is True, '改成自己应幂等成功'

    # 改名后实时同步仍能接上（新路径的会话可写、旧路径已不存在）
    _ws_write(session, content + '\n追加一行\n', book_id=book_id, name='人物.md')
    assert '追加一行' in _read(session, book_id, '人物.md')['content']
    try:
        _ws_connect(session, book_id=book_id, name='人物关系.md').close()
        raise AssertionError('旧路径不应再能开会话')
    except websocket.WebSocketBadStatusException:
        pass

    # --- 8. 截图：内容寻址、重复上传只落一份、按会话读取 ---
    png_a = _png((255, 0, 0))
    png_b = _png((0, 0, 255))
    up_a = session.post(ASSET_UPLOAD, data={'book_id': book_id},
                        files={'file': ('shot.png', png_a, 'image/png')}).json()
    assert up_a['success'] is True, up_a
    assert len(up_a['name']) == 20 and up_a['name'].endswith('.png'), up_a['name']
    up_a2 = session.post(ASSET_UPLOAD, data={'book_id': book_id},
                         files={'file': ('other-name.png', png_a, 'image/png')}).json()
    assert up_a2['name'] == up_a['name'], '同一张图应只落一份'
    up_b = session.post(ASSET_UPLOAD, data={'book_id': book_id},
                        files={'file': ('shot.png', png_b, 'image/png')}).json()
    assert up_b['name'] != up_a['name'], '不同内容不应撞名'
    asset_a = _asset_path(root_path, ebook_path, book_id, up_a['name'])
    assert os.path.exists(asset_a)
    assert os.path.getsize(asset_a) == len(png_a), '落盘字节数不一致'
    assets = os.listdir(os.path.join(root_path, ebook_path, 'notes', book_id, 'assets'))
    assert sorted(assets) == sorted([up_a['name'], up_b['name']]), f'资产目录内容异常: {assets}'

    resp = session.get(ASSET_GET, params={'book_id': book_id, 'name': up_a['name']})
    assert resp.status_code == 200
    assert resp.headers['Content-Type'].startswith('image/png')
    assert resp.content == png_a, '读回的字节与上传不一致'
    assert session.get(ASSET_GET, params={'book_id': book_id,
                                          'name': '../../etc/passwd'}).json()['fail_code'] == 'INVALID_ASSET_NAME'
    assert session.get(ASSET_GET, params={'book_id': book_id,
                                          'name': 'z' * 16 + '.png'}).json()['fail_code'] == 'INVALID_ASSET_NAME'
    assert session.get(ASSET_GET, params={'book_id': book_id,
                                          'name': '0' * 16 + '.png'}).json()['fail_code'] == 'NOTE_ASSET_NOT_FOUND'

    # --- 9. 删除：独占引用的截图随行，被别的笔记引用的留下；回收站开启时进回收站 ---
    assert _create(session, book_id, '笔记A')['success'] is True
    assert _create(session, book_id, '笔记B')['success'] is True
    _ws_write(session, f'![a](assets/{up_a["name"]})\n![b](assets/{up_b["name"]})\n',
              book_id=book_id, name='笔记A.md')
    _ws_write(session, f'![b](assets/{up_b["name"]})\n', book_id=book_id, name='笔记B.md')

    assert _delete(session, book_id, '笔记A.md')['success'] is True
    assert not os.path.exists(_note_path(root_path, ebook_path, book_id, '笔记A.md'))
    assert not os.path.exists(asset_a), '独占截图应随笔记删除'
    assert os.path.exists(_asset_path(root_path, ebook_path, book_id, up_b['name'])), \
        '被其它笔记引用的截图不应被删'

    recycle = session.post(f'{BASE_URL}/api/recycle/list', json={'page': 1, 'page_size': 100}).json()
    recycled = {i['original_name']: i['original_path'] for i in recycle['data']['items']}
    assert '笔记A.md' in recycled, f'笔记未进回收站: {recycled}'
    assert up_a['name'] in recycled, f'独占截图未进回收站: {recycled}'
    assert recycled[up_a['name']] == f'{ebook_path}/notes/{book_id}/assets/{up_a["name"]}', \
        '回收站里的相对路径不对，恢复后回不到原位'

    # 删除不存在 / 非法名
    assert _delete(session, book_id, '不存在.md')['fail_code'] == 'NOTE_NOT_FOUND'
    assert _delete(session, book_id, 'a/b')['fail_code'] == 'INVALID_NOTE_NAME'

    # --- 10. 关闭回收站后：物理删除 ---
    users = session.post(f'{BASE_URL}/api/user/list', json={}).json()
    me = next(u for u in users if u['username'] == 'admin')
    assert session.post(f'{BASE_URL}/api/user/update',
                        json={'id': me['id'], 'recycle_bin_path': None}).json()['success'] is True
    # 改用户会强制下线，重新登录
    assert session.post(f'{BASE_URL}/api/auth/login',
                        json={'username': 'admin', 'password': 'password123'}).json()['success'] is True
    info = session.post(f'{BASE_URL}/api/system/info').json()
    assert info['user']['recycle_bin_enabled'] is False, '回收站未按预期关闭'
    assert _delete(session, book_id, '笔记B.md')['success'] is True
    assert not os.path.exists(_note_path(root_path, ebook_path, book_id, '笔记B.md'))
    assert not os.path.exists(_asset_path(root_path, ebook_path, book_id, up_b['name'])), \
        '未开回收站时应物理删除'

    # --- 11. 书不存在 / 未配置电子书目录 ---
    assert _list(session, str(uuid.uuid4()))['fail_code'] == 'BOOK_NOT_FOUND'
    assert _create(session, '../../etc', 'x')['fail_code'] == 'BOOK_NOT_FOUND'
    assert session.get(ASSET_GET, params={'book_id': str(uuid.uuid4()),
                                          'name': '0' * 16 + '.png'}).json()['fail_code'] == 'BOOK_NOT_FOUND'
    assert session.post(ASSET_UPLOAD, data={'book_id': str(uuid.uuid4())},
                        files={'file': ('shot.png', png_a, 'image/png')}).json()['fail_code'] == 'BOOK_NOT_FOUND'
    assert session.post(ASSET_UPLOAD,
                        files={'file': ('shot.png', png_a, 'image/png')}).json()['fail_code'] == 'INVALID_PARAM'

    assert session.post(f'{BASE_URL}/api/user/set_ebook_path', json={'ebook_path': ''}).json()['success'] is True
    assert _list(session, book_id)['fail_code'] == 'EBOOK_NOT_CONFIGURED'
    assert _read(session, book_id, '人物.md')['fail_code'] == 'EBOOK_NOT_CONFIGURED'
    assert session.post(f'{BASE_URL}/api/user/set_ebook_path',
                        json={'ebook_path': ebook_path}).json()['success'] is True

    # --- 12. 跨用户隔离：别人的书读不到 ---
    other_root = os.path.join(os.path.dirname(root_path.rstrip('/\\')), 'data_other')
    os.makedirs(os.path.join(other_root, 'ebook_data'), exist_ok=True)
    created = session.post(f'{BASE_URL}/api/user/create',
                           json={'username': 'noteuser', 'password': 'password123',
                                 'root_path': other_root}).json()
    assert created['success'] is True, created
    other = requests.Session()
    assert other.post(f'{BASE_URL}/api/auth/login',
                      json={'username': 'noteuser', 'password': 'password123'}).json()['success'] is True
    assert other.post(f'{BASE_URL}/api/user/set_ebook_path',
                      json={'ebook_path': 'ebook_data'}).json()['success'] is True
    assert other.post(NOTE_LIST, json={'book_id': book_id}).json()['fail_code'] == 'BOOK_NOT_FOUND'
    assert other.post(NOTE_READ, json={'book_id': book_id,
                                       'name': '人物.md'}).json()['fail_code'] == 'BOOK_NOT_FOUND'
    assert other.get(ASSET_GET, params={'book_id': book_id,
                                        'name': '0' * 16 + '.png'}).json()['fail_code'] == 'BOOK_NOT_FOUND'

    # 未登录
    anon = requests.Session()
    assert anon.post(NOTE_LIST, json={'book_id': book_id}).json()['fail_code'] == 'NOT_LOGGED_IN'


if __name__ == '__main__':
    run_tests(test_ebook_note_api)
