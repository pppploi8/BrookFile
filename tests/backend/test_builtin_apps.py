import base64
import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from backend.test_utils import run_tests

from common import BASE_URL


def api(session, path, payload=None, expect=True):
    resp = session.post(f'{BASE_URL}/api{path}', json=payload or {}, timeout=60)
    data = resp.json()
    if expect:
        assert data.get('success'), (path, data)
        return data.get('data')
    return data


def app_call(session, app_id, method, payload=None, expect=True):
    return api(session, f'/apps/{app_id}/{method}', payload or {}, expect=expect)


def app_file(session, app_id, method, payload=None):
    resp = app_file_response(session, app_id, method, payload)
    assert resp.status_code == 200, resp.text
    if resp.headers.get('x-bf-file') != '1':
        raise AssertionError((method, resp.json()))
    return resp.content


def app_file_response(session, app_id, method, payload=None, headers=None):
    return session.post(
        f'{BASE_URL}/api/apps/{app_id}/{method}',
        json=payload or {},
        headers=headers or {},
        timeout=60,
    )


def app_save(session, app_id, method, data, payload=None, filename='upload.bin'):
    target = app_call(session, app_id, method, payload)
    upload = target.get('__bfUpload') or {}
    assert upload.get('token'), target
    resp = session.post(
        f'{BASE_URL}/api/apps/{app_id}/upload',
        params={'ticket': upload['token']},
        files={'file': (filename, data, 'application/octet-stream')},
        timeout=60,
    )
    result = resp.json()
    assert result.get('success'), result
    return result.get('data')


def bind(session, app_id, key, path):
    api(session, '/ai/apps/bindings/save', {'id': app_id, 'bindings': [{'dir_key': key, 'path': path}]})


def bind_many(session, app_id, bindings):
    api(session, '/ai/apps/bindings/save', {'id': app_id, 'bindings': bindings})


def enable(session, app_id):
    api(session, '/ai/apps/enable', {'id': app_id, 'enabled': True})


def test_builtin_apps(session, root_path):
    for name in ['notes', 'vault', 'library', 'library/books', 'schedule']:
        os.makedirs(os.path.join(root_path, name), exist_ok=True)

    data = api(session, '/ai/apps/list', {})
    ids = {item['id'] for item in data['items']}
    assert {'notes', 'passwords', 'ebooks', 'schedule', 'downloads'} <= ids, ids
    builtin_items = [item for item in data['items'] if item['id'] in {'notes', 'passwords', 'ebooks', 'schedule', 'downloads'}]
    assert all(not item.get('enabled') for item in builtin_items), builtin_items
    ebooks_item = next(item for item in builtin_items if item['id'] == 'ebooks')
    assert ebooks_item['renderMode'] == 'embedded', ebooks_item
    schedule_item = next(item for item in builtin_items if item['id'] == 'schedule')
    assert {'workdayGet', 'workdayRange'} <= {item['name'] for item in schedule_item['exports']}, schedule_item
    downloads_item = next(item for item in builtin_items if item['id'] == 'downloads')
    assert downloads_item['programNeeds'][0]['command'] == 'aria2c', downloads_item
    assert downloads_item['permissions']['process'] is True, downloads_item
    assert downloads_item['settingsReady'] is False, downloads_item

    manifest_path = os.path.join(
        os.path.dirname(os.path.abspath(__file__)), '..', '..',
        'backend', 'builtin-apps', 'schedule', 'app.json',
    )
    with open(manifest_path, 'r', encoding='utf-8') as f:
        schedule_manifest = json.load(f)
    schedule_cli = {item['name']: item for item in schedule_manifest['cli']}
    assert 'push' in schedule_manifest['requires']
    save_decl = schedule_cli['eventSave']
    assert 'reminder_day' in save_decl['input'] and 'reminder_time' in save_decl['input'], save_decl
    assert 'reminder_day' in save_decl['description'] and 'reminder_time' in save_decl['description'], save_decl
    assert '返回id' in save_decl['description'], save_decl
    assert len(save_decl['description']) <= 120 and len(save_decl['input']) <= 400, save_decl
    get_decl = schedule_cli['eventGet']
    assert 'reminder_day' in get_decl['description'] and 'reminder_time' in get_decl['description'], get_decl

    downloads_manifest_path = os.path.join(
        os.path.dirname(os.path.abspath(__file__)), '..', '..',
        'backend', 'builtin-apps', 'downloads', 'app.json',
    )
    with open(downloads_manifest_path, 'r', encoding='utf-8') as f:
        downloads_manifest = json.load(f)
    assert downloads_manifest['programs'] == [
        {'key': 'aria2', 'name': 'Aria2 程序', 'command': 'aria2c', 'required': True}
    ], downloads_manifest.get('programs')
    assert downloads_manifest['permissions']['process'] is True
    assert downloads_manifest['lifecycle'] == {'start': 'daemonStart', 'stop': 'daemonStop'}, downloads_manifest.get('lifecycle')
    assert 'sqlite' not in downloads_manifest['requires']
    assert 'push' in downloads_manifest['requires']
    downloads_cli = {item['name']: item for item in downloads_manifest['cli']}
    assert {'taskList', 'taskAdd', 'taskFiles', 'taskStart', 'taskPause', 'taskResume', 'taskCancel', 'taskDelete', 'taskFileDelete', 'settingsGet', 'settingsSet', 'trackerGet', 'trackerSet', 'daemonStatus', 'daemonRestart'} <= set(downloads_cli)
    assert '不启动' in downloads_cli['taskAdd']['description']
    assert 'headers' in downloads_cli['taskAdd']['description']
    assert 'warning' in downloads_cli['taskAdd']['description']
    assert 'checksum' in downloads_cli['taskAdd']['input']
    assert len(downloads_cli['taskAdd']['input']) <= 400
    assert 'files' in downloads_cli['taskFiles']['description']
    assert 'indexes' in downloads_cli['taskStart']['description']
    assert 'uploadLimitKb' in downloads_cli['settingsSet']['description']
    assert 'uploadLimit' in downloads_cli['settingsGet']['description']
    assert 'cleanup' in downloads_cli['taskDelete']['input']
    assert 'status' in downloads_cli['taskList']['description']
    assert 'range' not in downloads_cli['taskList']['description']
    assert 'query' in downloads_cli['taskList']['description']
    assert 'offset' in downloads_cli['taskList']['input']
    assert 'limit' in downloads_cli['taskList']['input']

    bind(session, 'notes', 'notes', 'notes')
    bind(session, 'passwords', 'vault', 'vault')
    bind(session, 'schedule', 'data', 'schedule')
    bind_many(session, 'ebooks', [
        {'dir_key': 'library', 'path': 'library'},
        {'dir_key': 'books', 'path': 'library/books'},
    ])
    for app_id in ('notes', 'passwords', 'ebooks', 'schedule'):
        enable(session, app_id)

    print('--- /_appkit ---')
    resp = session.get(f'{BASE_URL}/_appkit/1/bf.js')
    assert resp.status_code == 200 and 'BrookFile' in resp.text
    assert 'function file(' in resp.text
    assert 'bf:chrome-title' in resp.text and 'setTitle' in resp.text
    assert 'bf:chrome-title-visible' in resp.text and 'hideTitle' in resp.text and 'showTitle' in resp.text
    resp = session.get(f'{BASE_URL}/_appkit/1/ui.js')
    assert resp.status_code == 200 and len(resp.text) > 100000
    assert 'immutable' in resp.headers.get('cache-control', '')
    resp = session.get(f'{BASE_URL}/_appkit/1/ui.css')
    assert resp.status_code == 200 and len(resp.text) > 100000
    resp = session.get(f'{BASE_URL}/_appkit/1/tokens.css')
    assert resp.status_code == 200 and '--bf-bg' in resp.text
    assert session.get(f'{BASE_URL}/_appkit/9/ui.js').status_code == 404

    print('--- 内置应用缓存 ---')
    page = session.get(f'{BASE_URL}/api/apps/notes/site/')
    assert page.status_code == 200, page.text
    assert page.headers.get('cache-control') == 'no-store'
    asset_path = re.search(r'src="\./(assets/[^"]+\.js)"', page.text)
    assert asset_path, page.text[:500]
    asset = session.get(f'{BASE_URL}/api/apps/notes/site/{asset_path.group(1)}')
    assert asset.status_code == 200, asset.text
    assert 'immutable' in asset.headers.get('cache-control', ''), asset.headers

    print('--- 云笔记 ---')
    orphan_notebook = os.path.join(root_path, 'notes', 'orphan')
    os.makedirs(orphan_notebook, exist_ok=True)
    with open(os.path.join(orphan_notebook, '.notebook.json'), 'w', encoding='utf-8') as f:
        json.dump({'name': '孤儿笔记'}, f)
    listed = app_call(session, 'notes', 'notebookList', {})
    assert not any(item['path'] == 'orphan' for item in listed['notebooks']), '笔记列表不应自动扫描未登记的目录'
    app_call(session, 'notes', 'notebookOpen', {'path': 'orphan', 'name': '孤儿笔记', 'description': '', 'encrypted': False})
    listed = app_call(session, 'notes', 'notebookList', {})
    assert any(item['path'] == 'orphan' for item in listed['notebooks']), '显式选择目录后应登记笔记库'
    app_call(session, 'notes', 'notebookDelete', {'id': 'orphan'})
    assert os.path.isdir(orphan_notebook), '删除笔记本不应删除目录文件'
    listed = app_call(session, 'notes', 'notebookList', {})
    assert not any(item['path'] == 'orphan' for item in listed['notebooks'])
    created = app_call(session, 'notes', 'notebookCreate', {'path': 'test', 'name': '测试笔记', 'description': '', 'encrypted': False})
    assert created['id'] == 'test', created
    browse = app_call(session, 'notes', 'browse', {'path': ''})
    assert any(item['name'] == 'test' and item['file_type'] == 'directory' for item in browse['files']), browse
    saved = app_call(session, 'notes', 'noteSave', {'notebookId': 'test', 'path': 'hello.md', 'content': '# 标题\n\n第一章 内容'})
    assert saved['hash'], saved
    tree = app_call(session, 'notes', 'noteTree', {'notebookId': 'test'})
    assert any(node.get('path') == 'hello.md' for node in tree['tree']), tree
    read = app_call(session, 'notes', 'noteRead', {'notebookId': 'test', 'path': 'hello.md'})
    assert '第一章 内容' in read['content']
    assert read.get('sync_enabled') is True, read
    assert read.get('sync_forced') is False, read
    disabled_sync = app_call(session, 'notes', 'noteSyncSet', {'notebookId': 'test', 'path': 'hello.md', 'enabled': False})
    assert disabled_sync.get('sync_enabled') is False, disabled_sync
    forced_sync = app_call(session, 'notes', 'quickNoteSelect', {'notebookId': 'test', 'path': 'hello.md'})
    assert forced_sync.get('sync_forced') is True, forced_sync
    read_forced = app_call(session, 'notes', 'noteRead', {'notebookId': 'test', 'path': 'hello.md'})
    assert read_forced.get('sync_enabled') is True and read_forced.get('sync_forced') is True, read_forced
    locked_sync = app_call(session, 'notes', 'noteSyncSet', {'notebookId': 'test', 'path': 'hello.md', 'enabled': False}, expect=False)
    locked_detail = locked_sync.get('data') if isinstance(locked_sync.get('data'), dict) else locked_sync
    assert locked_detail.get('success') is False and locked_detail.get('fail_code') == 'QUICK_NOTE_WIDGET_IN_USE', locked_sync
    app_call(session, 'notes', 'noteCreateFolder', {'notebookId': 'test', 'path': '归档'})
    renamed = app_call(session, 'notes', 'noteRename', {'notebookId': 'test', 'oldPath': 'hello.md', 'newName': '改名笔记.md'})
    assert renamed['new_path'] == '改名笔记.md', renamed
    quick_after_rename = app_call(session, 'notes', 'quickNoteWidgetGet', {})
    assert quick_after_rename.get('configured') is True, quick_after_rename
    assert quick_after_rename.get('note_path') == '改名笔记.md', quick_after_rename
    app_call(session, 'notes', 'noteSave', {'notebookId': 'test', 'path': '改名笔记.md', 'content': '# 标题\n\n全文索引 内容 更新'})
    hits = app_call(session, 'notes', 'noteSearch', {'keyword': '全文索引'})
    for _ in range(10):
        if any(hit['note_path'] == '改名笔记.md' for hit in hits['results']):
            break
        time.sleep(0.3)
        hits = app_call(session, 'notes', 'noteSearch', {'keyword': '全文索引'})
    assert any(hit['note_path'] == '改名笔记.md' for hit in hits['results']), hits
    app_call(session, 'notes', 'noteBatchDelete', {'notebookId': 'test', 'paths': ['改名笔记.md']})
    assert not os.path.exists(os.path.join(root_path, 'notes', 'test', '改名笔记.md'))
    app_call(session, 'notes', 'quickNoteClear', {})

    print('--- 密码库 ---')
    vault = {
        'version': 1,
        'salt': 'c2FsdA==',
        'rounds': 100000,
        'signature_iv': 'aXY=',
        'data_iv': 'aXY=',
        'signature': 'c2ln',
        'data': 'ZGF0YQ==',
        'data_mac': 'bWFj'
    }
    encoded = base64.b64encode(json.dumps(vault, ensure_ascii=False).encode('utf-8')).decode('ascii')
    orphan_vault = os.path.join(root_path, 'vault', 'orphan.vault')
    with open(orphan_vault, 'w', encoding='utf-8') as f:
        json.dump({'version': 1, 'data': 'ZGF0YQ=='}, f)
    listed = app_call(session, 'passwords', 'vaultList', {})
    assert not listed['vaults'], '密码库列表不应自动扫描未登记的 vault 文件'
    os.remove(orphan_vault)
    created_vault = app_call(session, 'passwords', 'vaultCreate', {'filename': 'demo.vault', 'name': '演示密码库', 'file_data': encoded})
    assert created_vault['id'], created_vault
    listed = app_call(session, 'passwords', 'vaultList', {})
    assert any(item['filename'] == 'demo.vault' for item in listed['vaults']), listed
    browse = app_call(session, 'passwords', 'browse', {'path': ''})
    assert any(item['name'] == 'demo.vault' and item['file_type'] == 'file' for item in browse['files']), browse
    got = app_file(session, 'passwords', 'readFile', {'path': 'demo.vault'})
    assert 'salt' in got.decode('utf-8')
    app_call(session, 'passwords', 'vaultDelete', {'id': created_vault['id']})
    assert os.path.exists(os.path.join(root_path, 'vault', 'demo.vault')), '删除密码库不应删除文件'
    listed = app_call(session, 'passwords', 'vaultList', {})
    assert not listed['vaults'], '删除密码库后索引应为空'

    print('--- 电子书 ---')
    orphan_book = os.path.join(root_path, 'library', 'books', 'orphan.txt')
    with open(orphan_book, 'w', encoding='utf-8') as f:
        f.write('孤儿电子书')
    books = app_call(session, 'ebooks', 'listBooks', {})
    assert not any(item['path'] == 'orphan.txt' for item in books['books']), '电子书列表不应自动扫描未登记的书籍'
    os.remove(orphan_book)
    book_text = ('第一回 测试\n\n' + '这是电子书正文。\n' * 200).encode('utf-8')
    with open(os.path.join(root_path, 'library', 'books', 'sample.txt'), 'wb') as f:
        f.write(book_text)
    large_text = ('大文件测试\n' * (9 * 1024 * 1024 // len('大文件测试\n'.encode('utf-8')))).encode('utf-8')
    with open(os.path.join(root_path, 'library', 'books', 'large.txt'), 'wb') as f:
        f.write(large_text)
    browse = app_call(session, 'ebooks', 'browse', {'path': ''})
    assert any(item['name'] == 'sample.txt' and item['file_type'] == 'file' for item in browse['files']), browse
    scanned = app_call(session, 'ebooks', 'shelfAdd', {'items': [{'path': 'sample.txt'}, {'path': 'large.txt'}]})
    assert len(scanned['added']) == 2, scanned
    batch = scanned['batch_id']
    for _ in range(40):
        progress = app_call(session, 'ebooks', 'scanProgress', {'batchId': batch})
        if not progress['is_running'] and progress['state'] in ('succeeded', 'failed', 'missing'):
            break
        time.sleep(0.5)
    books = app_call(session, 'ebooks', 'listBooks', {})
    book = next(item for item in books['books'] if item['path'] == 'sample.txt')
    large_book = next(item for item in books['books'] if item['path'] == 'large.txt')
    meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': book['id']})
    assert meta['book']['read_size'] == len(book_text), meta['book']
    assert len(meta['chapters']) == 1, meta['chapters']
    assert meta['chapters'][0]['title'] == '第一回 测试' and meta['chapters'][0]['location'] == '0', meta['chapters']
    large_meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': large_book['id']})
    assert len(large_meta['chapters']) > 1, large_meta['chapters'][:3]
    assert all(int(c['hard_split']) == 1 for c in large_meta['chapters'][:3]), large_meta['chapters'][:3]
    offsets = [int(c['location']) for c in large_meta['chapters']]
    assert offsets[0] == 0 and offsets == sorted(set(offsets)), offsets[:5]
    for off in (offsets[1], offsets[len(offsets) // 2], offsets[-1]):
        assert 0 < off < len(large_text) and large_text[off - 1:off] == b'\n', off
        assert large_text[off:off + 15].decode('utf-8') == '大文件测试', off
    gbk_text = '第一章 开端\n' + '这是GBK编码的中文正文，用于验证自动检测与章节偏移。' * 12 + '\n第二章 后续\n' + '第二章内容继续。' * 12 + '\n'
    gbk_raw = gbk_text.encode('gbk')
    with open(os.path.join(root_path, 'library', 'books', 'gbk.txt'), 'wb') as f:
        f.write(gbk_raw)
    utf16_text = '第一章 序幕\n' + '这是UTF-16LE无BOM的中文正文，用于验证编码检测与章节偏移。' * 12 + '\n第二章 尾声\n' + '第二章文本继续。' * 12 + '\n'
    utf16_raw = utf16_text.encode('utf-16-le')
    with open(os.path.join(root_path, 'library', 'books', 'utf16.txt'), 'wb') as f:
        f.write(utf16_raw)
    encoded_added = app_call(session, 'ebooks', 'shelfAdd', {'items': [{'path': 'gbk.txt'}, {'path': 'utf16.txt'}]})
    assert len(encoded_added['added']) == 2, encoded_added
    for _ in range(40):
        progress = app_call(session, 'ebooks', 'scanProgress', {'batchId': encoded_added['batch_id']})
        if not progress['is_running'] and progress['state'] in ('succeeded', 'failed', 'missing'):
            break
        time.sleep(0.5)
    books = app_call(session, 'ebooks', 'listBooks', {})
    gbk_book = next(item for item in books['books'] if item['path'] == 'gbk.txt')
    utf16_book = next(item for item in books['books'] if item['path'] == 'utf16.txt')
    gbk_meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': gbk_book['id']})
    utf16_meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': utf16_book['id']})
    assert gbk_meta['book']['txt_encoding'] == 'gb18030', gbk_meta['book']
    assert utf16_meta['book']['txt_encoding'] == 'utf-16le', utf16_meta['book']
    assert [(c['title'], int(c['location'])) for c in gbk_meta['chapters']] == [
        ('第一章 开端', 0),
        ('第二章 后续', gbk_raw.find('第二章 后续'.encode('gbk'))),
    ], gbk_meta['chapters']
    assert [(c['title'], int(c['location'])) for c in utf16_meta['chapters']] == [
        ('第一章 序幕', 0),
        ('第二章 尾声', utf16_raw.find('第二章 尾声'.encode('utf-16-le'))),
    ], utf16_meta['chapters']
    long_line_text = '第一章 超长单行' + ('这是一段没有换行的超长文本，用于验证后端流式索引不会累积整行。' * 4000)
    long_line_raw = long_line_text.encode('utf-8')
    with open(os.path.join(root_path, 'library', 'books', 'longline.txt'), 'wb') as f:
        f.write(long_line_raw)
    long_added = app_call(session, 'ebooks', 'shelfAdd', {'items': [{'path': 'longline.txt'}]})
    assert len(long_added['added']) == 1, long_added
    for _ in range(40):
        progress = app_call(session, 'ebooks', 'scanProgress', {'batchId': long_added['batch_id']})
        if not progress['is_running'] and progress['state'] in ('succeeded', 'failed', 'missing'):
            break
        time.sleep(0.5)
    books = app_call(session, 'ebooks', 'listBooks', {})
    long_book = next(item for item in books['books'] if item['path'] == 'longline.txt')
    long_meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': long_book['id']})
    long_chapters = long_meta['chapters']
    assert long_meta['book']['txt_encoding'] == 'utf-8', long_meta['book']
    assert len(long_chapters) > 1, long_chapters
    long_offsets = [int(c['location']) for c in long_chapters]
    assert long_offsets[0] == 0 and long_offsets == sorted(set(long_offsets)), long_offsets
    for off in long_offsets[1:]:
        assert 0 < off < len(long_line_raw), off
        long_line_raw[off:off + 15].decode('utf-8')
    long_read = app_file(session, 'ebooks', 'downloadBook', {'bookId': long_book['id']})
    assert long_read == long_line_raw
    gbk_long_text = ('这是一段没有换行的超长文本，用于验证GBK流式索引。' * 3000)
    gbk_long_raw = gbk_long_text.encode('gbk')
    with open(os.path.join(root_path, 'library', 'books', 'longline_gbk.txt'), 'wb') as f:
        f.write(gbk_long_raw)
    gbk_long_added = app_call(session, 'ebooks', 'shelfAdd', {'items': [{'path': 'longline_gbk.txt'}]})
    assert len(gbk_long_added['added']) == 1, gbk_long_added
    for _ in range(40):
        progress = app_call(session, 'ebooks', 'scanProgress', {'batchId': gbk_long_added['batch_id']})
        if not progress['is_running'] and progress['state'] in ('succeeded', 'failed', 'missing'):
            break
        time.sleep(0.5)
    books = app_call(session, 'ebooks', 'listBooks', {})
    gbk_long_book = next(item for item in books['books'] if item['path'] == 'longline_gbk.txt')
    gbk_long_meta = app_call(session, 'ebooks', 'bookMeta', {'bookId': gbk_long_book['id']})
    gbk_long_chapters = gbk_long_meta['chapters']
    assert gbk_long_meta['book']['txt_encoding'] == 'gb18030', gbk_long_meta['book']
    assert len(gbk_long_chapters) > 1, gbk_long_chapters
    expected_second = len(gbk_long_text[:65536].encode('gbk'))
    assert int(gbk_long_chapters[1]['location']) == expected_second, gbk_long_chapters[:2]
    assert gbk_long_raw[expected_second:].decode('gbk')
    read = app_file(session, 'ebooks', 'downloadBook', {'bookId': book['id']})
    assert read.startswith('第一回'.encode('utf-8'))
    full = app_file_response(session, 'ebooks', 'downloadBook', {'bookId': book['id']})
    assert full.status_code == 200, full.text
    assert full.headers.get('x-bf-file') == '1', full.headers
    assert full.headers.get('accept-ranges') == 'bytes', full.headers
    assert int(full.headers['content-length']) == len(book_text), full.headers
    partial = app_file_response(
        session, 'ebooks', 'downloadBook', {'bookId': book['id']},
        headers={'Range': 'bytes=5-15'},
    )
    assert partial.status_code == 206, partial.text
    assert partial.headers.get('content-range') == f'bytes 5-15/{len(book_text)}', partial.headers
    assert int(partial.headers['content-length']) == 11, partial.headers
    assert partial.content == book_text[5:16], partial.content
    invalid = app_file_response(
        session, 'ebooks', 'downloadBook', {'bookId': book['id']},
        headers={'Range': 'bytes=999999-'},
    )
    assert invalid.status_code == 416, invalid.text
    assert invalid.headers.get('content-range') == f'bytes */{len(book_text)}', invalid.headers
    resp = app_file(session, 'ebooks', 'downloadBook', {'bookId': large_book['id']})
    assert resp == large_text, (len(resp), len(large_text))
    app_call(session, 'ebooks', 'saveProgress', {'bookId': book['id'], 'slot': 1, 'coord': '{"page":50}', 'summary': '第 50 页'})
    progress = app_call(session, 'ebooks', 'getProgress', {'bookId': book['id']})
    assert progress['slots'][0]['summary'] == '第 50 页', progress
    relink = app_call(session, 'ebooks', 'shelfRelink', {'bookId': book['id'], 'newPath': ''}, expect=False)
    assert not relink.get('success') and relink.get('fail_code') in ('FILE_NOT_FOUND', 'INVALID_FILE_PATH', 'APP_METHOD_FAILED'), relink
    app_call(session, 'ebooks', 'shelfRemove', {'bookId': book['id']})
    assert os.path.exists(os.path.join(root_path, 'library', 'books', 'sample.txt'))
    remaining = app_call(session, 'ebooks', 'listBooks', {})
    assert all(item['id'] != book['id'] for item in remaining['books']), remaining

    print('--- 日程 ---')
    weekly = app_call(session, 'schedule', 'eventSave', {
        'title': '每周例会', 'start': '2026-12-02 17:30', 'duration': 60,
        'all_day': False, 'repeat': 'weekly', 'reminder': 15,
        'location': '会议室', 'description': '测试重复日程',
    })
    assert weekly['id'], weekly
    event = app_call(session, 'schedule', 'eventGet', {'id': weekly['id']})['event']
    assert event['title'] == '每周例会' and event['repeat'] == 'weekly', event
    items = app_call(session, 'schedule', 'eventList', {'start': '2026-12-02', 'end': '2026-12-31'})['items']
    assert [item['date'] for item in items if item['title'] == '每周例会'] == ['2026-12-02', '2026-12-09', '2026-12-16', '2026-12-23', '2026-12-30'], items
    monthly = app_call(session, 'schedule', 'eventSave', {
        'title': '月末对账', 'start': '2026-01-31 09:00', 'duration': 30,
        'all_day': False, 'repeat': 'monthly', 'reminder': -1,
        'location': '', 'description': '',
    })
    feb = app_call(session, 'schedule', 'eventList', {'start': '2026-02-01', 'end': '2026-02-28'})['items']
    assert [item['date'] for item in feb if item['title'] == '月末对账'] == ['2026-02-28'], feb
    all_day = app_call(session, 'schedule', 'eventSave', {
        'title': '全天提醒', 'start': '2026-12-03', 'duration': 1440,
        'all_day': True, 'repeat': 'none', 'reminder': 0,
        'reminder_day': -1, 'reminder_time': '18:30',
        'location': '', 'description': '',
    })
    all_day_event = app_call(session, 'schedule', 'eventGet', {'id': all_day['id']})['event']
    assert all_day_event['reminder_day'] == -1, all_day_event
    assert all_day_event['reminder_time'] == '18:30', all_day_event
    updated = app_call(session, 'schedule', 'eventSave', {'id': weekly['id'], 'title': '每周例会（改）'})
    updated_event = app_call(session, 'schedule', 'eventGet', {'id': updated['id']})['event']
    assert updated_event['title'] == '每周例会（改）' and updated_event['start'] == '2026-12-02 17:30', updated_event
    iso = app_call(session, 'schedule', 'eventSave', {'title': 'ISO 时间', 'start': '2026-12-04T09:00:00', 'duration': 30})
    iso_event = app_call(session, 'schedule', 'eventGet', {'id': iso['id']})['event']
    assert iso_event['start'] == '2026-12-04 09:00', iso_event
    bad_date = app_call(session, 'schedule', 'eventSave', {'title': '非法日期', 'start': '2026-02-30 10:00'}, expect=False)
    assert bad_date.get('fail_code') == 'INVALID_START', bad_date
    missing = app_call(session, 'schedule', 'eventSave', {'id': 'evt_missing_xxx', 'title': '不存在', 'start': '2026-12-04 09:00'}, expect=False)
    assert missing.get('fail_code') == 'NOT_FOUND', missing
    app_call(session, 'schedule', 'eventDelete', {'id': iso['id']})
    app_call(session, 'schedule', 'eventDelete', {'id': weekly['id']})
    app_call(session, 'schedule', 'eventDelete', {'id': monthly['id']})
    app_call(session, 'schedule', 'eventDelete', {'id': all_day['id']})
    holidays = app_call(session, 'schedule', 'holidayGet', {'year': 2026})
    assert holidays['year'] == 2026 and isinstance(holidays['days'], list), holidays
    if holidays['days']:
        jan1 = [item for item in holidays['days'] if item['date'] == '2026-01-01']
        assert jan1 and jan1[0]['off'] is True, holidays['days'][:5]
        jan4 = [item for item in holidays['days'] if item['date'] == '2026-01-04']
        assert jan4 and jan4[0]['off'] is False, holidays['days'][:5]
    cached = app_call(session, 'schedule', 'holidayGet', {'year': 2026})
    assert cached['cached'] is True, cached
    weekend = app_call(session, 'schedule', 'workdayGet', {'date': '2026-01-03'})
    assert weekend['workday'] is False and weekend['weekend'] is True, weekend
    monday = app_call(session, 'schedule', 'workdayGet', {'date': '2026-01-05'})
    assert monday['workday'] is True and monday['weekend'] is False, monday
    if holidays['days']:
        off = app_call(session, 'schedule', 'workdayGet', {'date': '2026-01-01'})
        assert off['workday'] is False and off['holiday'] is True, off
        makeup = app_call(session, 'schedule', 'workdayGet', {'date': '2026-01-04'})
        assert makeup['workday'] is True and makeup['makeup'] is True, makeup
    rng = app_call(session, 'schedule', 'workdayRange', {'start': '2026-01-01', 'end': '2026-01-04'})
    assert len(rng['days']) == 4, rng
    assert rng['workdays'] + rng['restdays'] == 4, rng
    bad_workday = app_call(session, 'schedule', 'workdayGet', {'date': '2026-13-01'}, expect=False)
    assert bad_workday.get('fail_code') == 'INVALID_DATE', bad_workday
    bad_year = app_call(session, 'schedule', 'holidayGet', {'year': 0}, expect=False)
    assert bad_year.get('fail_code') == 'INVALID_PARAMETER', bad_year
    assert os.path.exists(os.path.join(root_path, 'schedule', 'schedule.db'))

    print('--- 页面与内置保护 ---')
    resp = session.get(f'{BASE_URL}/api/apps/notes/site/')
    assert resp.status_code == 200
    assert 'id="app"' in resp.text and 'assets/index-' in resp.text
    assert 'window.BF_APP' in resp.text and '/_appkit/1/bf.js' in resp.text
    resp = session.get(f'{BASE_URL}/api/apps/passwords/site/')
    assert resp.status_code == 200
    assert 'id="app"' in resp.text and 'assets/index-' in resp.text
    resp = session.get(f'{BASE_URL}/api/apps/ebooks/site/')
    assert resp.status_code == 200
    assert 'id="app"' in resp.text and 'assets/index-' in resp.text
    assert 'window.BF_APP' in resp.text and '/_appkit/1/bf.js' in resp.text
    resp = session.get(f'{BASE_URL}/api/apps/schedule/site/')
    assert resp.status_code == 200
    assert 'id="app"' in resp.text and 'assets/index-' in resp.text
    assert 'window.BF_APP' in resp.text and '/_appkit/1/bf.js' in resp.text
    data = api(session, '/ai/admin/apps/delete', {'id': 'notes'}, expect=False)
    assert not data.get('success') and data.get('fail_code') == 'BUILTIN_APP_PROTECTED', data


if __name__ == '__main__':
    run_tests(test_builtin_apps)
