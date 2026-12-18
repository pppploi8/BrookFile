import io
import json
import os
import sys
import zipfile

import requests

from test_utils import run_tests, BASE_URL

ICON_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>'


def make_skin_zip(version='1.0.0', extra=None, skin_id='test-skin', name='测试皮肤'):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, 'w') as zf:
        zf.writestr('skin.json', json.dumps({
            'id': skin_id,
            'name': name,
            'version': version,
            'description': f'{name}描述',
            'author': 'pytest',
            'style': 'style.css',
            'scripts': ['skin.js'],
        }, ensure_ascii=False))
        zf.writestr('style.css', f'html[data-skin="{skin_id}"] .home-container {{ background: #123456; /* {version} */ }}')
        zf.writestr('skin.js', 'window.BrookFileSkin = { mount(root) { root.setAttribute("data-test-skin", "1"); } }')
        zf.writestr('assets/bg.svg', ICON_SVG)
        for name, content in (extra or {}).items():
            zf.writestr(name, content)
    return buf.getvalue()


def authorize_connection(session, client_name='skin-test-cli'):
    code = session.post(f'{BASE_URL}/api/skill/auth/start', json={'client_name': client_name}).json()['data']['code']
    resp = session.post(f'{BASE_URL}/api/ai/device/authorize', json={
        'code': code,
        'client_name': client_name,
        'validity_days': 0,
        'dirs': [],
        'memory_dir': '',
    }).json()
    assert resp.get('success'), resp
    token = session.post(f'{BASE_URL}/api/skill/auth/poll', json={'code': code}).json()['data']['token']
    return token


def submit_skin(token, content, filename='skin.zip'):
    return requests.post(
        f'{BASE_URL}/api/skill/skin/submit',
        files={'package': (filename, content, 'application/zip')},
        headers={'Authorization': 'Bearer ' + token},
        timeout=60,
    )


def skill_post(token, path, payload=None):
    return requests.post(
        f'{BASE_URL}{path}',
        json=payload or {},
        headers={'Authorization': 'Bearer ' + token},
        timeout=60,
    ).json()


def test_skin_api(session, root_path):
    workdir = os.path.dirname(root_path)
    skins_dir = os.path.join(workdir, 'skins')

    anon = requests.Session()
    resp = anon.post(f'{BASE_URL}/api/skins/list', json={}).json()
    assert resp.get('success') is False and resp.get('fail_code') == 'NOT_LOGGED_IN', resp

    token = authorize_connection(session)

    resp = session.post(f'{BASE_URL}/api/skins/list', json={}).json()
    assert resp['success'] and resp['data']['items'] == [] and resp['data']['current'] is None

    missing = submit_skin(token, zip_bytes_without_skin()).json()
    assert missing.get('success') is False and missing.get('fail_code') == 'SKIN_JSON_MISSING', missing

    invalid_zip = io.BytesIO()
    with zipfile.ZipFile(invalid_zip, 'w') as zf:
        zf.writestr('skin.json', json.dumps({'id': 'Bad_ID', 'name': '', 'version': '', 'style': 'missing.css'}))
    invalid = submit_skin(token, invalid_zip.getvalue()).json()
    assert invalid.get('success') is False and invalid.get('fail_code') == 'SKIN_JSON_INVALID', invalid
    assert len(invalid.get('errors') or []) >= 3, invalid

    print('--- 提交新皮肤进入 pending ---')
    resp = submit_skin(token, make_skin_zip('1.0.0')).json()
    assert resp.get('success'), resp
    assert resp['data']['skin_id'] == 'test-skin'
    assert resp['data']['status'] == 'pending'
    assert resp['data']['preview_url'] == '/skins/preview/test-skin?target=pending'
    assert os.path.isfile(os.path.join(skins_dir, 'test-skin', 'pending', 'skin.json'))
    assert not os.path.exists(os.path.join(skins_dir, 'test-skin', 'skin.json'))

    status = skill_post(token, '/api/skill/skin/status', {'skin_id': 'test-skin'})['data']
    assert status['has_pending'] and not status['has_active'] and not status['is_active'], status
    listing = skill_post(token, '/api/skill/skin/list')['data']
    assert len(listing['items']) == 1 and listing['items'][0]['has_pending'], listing

    detail = session.post(f'{BASE_URL}/api/skins/detail', json={'skin_id': 'test-skin', 'target': 'pending'}).json()
    assert detail['success'], detail
    assert detail['data']['style_url'].endswith('/api/skins/files/test-skin/pending/style.css?v=1'), detail
    assert detail['data']['script_urls'] == ['/api/skins/files/test-skin/pending/skin.js?v=1'], detail

    css = session.get(f'{BASE_URL}/api/skins/files/test-skin/pending/style.css')
    assert css.status_code == 200 and '1.0.0' in css.text and 'text/css' in css.headers.get('content-type', '')
    asset = session.get(f'{BASE_URL}/api/skins/files/test-skin/pending/assets/bg.svg')
    assert asset.status_code == 200 and 'image/svg+xml' in asset.headers.get('content-type', '')
    assert session.get(f'{BASE_URL}/api/skins/files/test-skin/pending/../meta.json').status_code in (404, 400)
    assert session.get(f'{BASE_URL}/api/skins/files/test-skin/pending/meta.json').status_code == 404

    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] is None and state['skin'] is None, state

    print('--- 确认并应用 ---')
    assert session.post(f'{BASE_URL}/api/skins/accept', json={'skin_id': 'test-skin'}).json()['success']
    assert not os.path.exists(os.path.join(skins_dir, 'test-skin', 'pending'))
    assert os.path.isfile(os.path.join(skins_dir, 'test-skin', 'skin.json'))
    assert session.post(f'{BASE_URL}/api/skins/activate', json={'skin_id': 'test-skin'}).json()['success']
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] == 'test-skin' and state['skin']['version'] == '1.0.0', state
    assert state['skin']['base_url'] == '/api/skins/files/test-skin/active'

    print('--- 更新进入 pending，线上版本不受影响 ---')
    resp = submit_skin(token, make_skin_zip('1.0.1')).json()
    assert resp['success'] and resp['data']['status'] == 'update_pending', resp
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['skin']['version'] == '1.0.0', state
    pending = session.post(f'{BASE_URL}/api/skins/detail', json={'skin_id': 'test-skin', 'target': 'pending'}).json()
    assert pending['success'] and pending['data']['version'] == '1.0.1', pending
    assert pending['data']['style_url'].endswith('style.css?v=2'), pending

    print('--- 放弃更新 ---')
    assert session.post(f'{BASE_URL}/api/skins/reject', json={'skin_id': 'test-skin'}).json()['success']
    assert not os.path.exists(os.path.join(skins_dir, 'test-skin', 'pending'))
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['skin']['version'] == '1.0.0', state

    print('--- 确认更新并备份旧版本 ---')
    assert submit_skin(token, make_skin_zip('1.0.2')).json()['success']
    assert session.post(f'{BASE_URL}/api/skins/accept', json={'skin_id': 'test-skin'}).json()['success']
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['skin']['version'] == '1.0.2' and state['skin']['revision'] == 2, state
    backup_root = os.path.join(skins_dir, 'test-skin', 'backup')
    backups = os.listdir(backup_root)
    assert len(backups) == 1, backups
    with open(os.path.join(backup_root, backups[0], 'skin.json'), encoding='utf-8') as f:
        assert json.load(f)['version'] == '1.0.0'

    print('--- 导出全部皮肤 ---')
    second = submit_skin(token, make_skin_zip('2.0.0', skin_id='second-skin', name='第二皮肤')).json()
    assert second.get('success'), second
    assert session.post(f'{BASE_URL}/api/skins/accept', json={'skin_id': 'second-skin'}).json()['success']
    export_resp = session.post(f'{BASE_URL}/api/skins/export', json={})
    assert export_resp.status_code == 200 and export_resp.headers.get('content-type', '').startswith('application/zip')
    export_bytes = export_resp.content
    with zipfile.ZipFile(io.BytesIO(export_bytes)) as zf:
        names = zf.namelist()
        assert 'test-skin/skin.json' in names and 'second-skin/skin.json' in names, names
        assert not any('/backup/' in name or '/pending/' in name for name in names), names

    taken = session.post(
        f'{BASE_URL}/api/skins/import',
        files={'package': ('skins.zip', export_bytes, 'application/zip')},
    ).json()
    assert taken.get('success') is False and taken.get('fail_code') == 'SKIN_ID_TAKEN', taken

    print('--- 导入皮肤 ---')
    imported = session.post(
        f'{BASE_URL}/api/skins/import',
        files={'package': ('imported-skin.zip', make_skin_zip('3.0.0', skin_id='imported-skin', name='导入皮肤'), 'application/zip')},
    ).json()
    assert imported.get('success') and imported['data']['count'] == 1, imported
    assert imported['data']['imported'][0]['id'] == 'imported-skin'
    assert os.path.isfile(os.path.join(skins_dir, 'imported-skin', 'skin.json'))

    print('--- 备份全部皮肤与检查备份 ---')
    anon_backup = anon.post(f'{BASE_URL}/api/skins/backup_all', json={'dir': ''}).json()
    assert anon_backup.get('success') is False and anon_backup.get('fail_code') == 'NOT_LOGGED_IN', anon_backup
    backup = session.post(f'{BASE_URL}/api/skins/backup_all', json={'dir': ''}).json()
    assert backup.get('success') and backup['data']['count'] == 3, backup
    backup_file = backup['data']['file']
    assert os.path.isfile(os.path.join(root_path, backup_file)), backup_file
    inspected = session.post(f'{BASE_URL}/api/skins/backup_inspect', json={'path': backup_file}).json()
    assert inspected.get('success') and len(inspected['data']['skins']) == 3, inspected
    ids = {item['id'] for item in inspected['data']['skins']}
    assert ids == {'test-skin', 'second-skin', 'imported-skin'} and all(item['exists'] for item in inspected['data']['skins']), inspected

    print('--- 从备份恢复全部皮肤（覆盖并备份旧版本） ---')
    restored = session.post(f'{BASE_URL}/api/skins/restore', json={
        'path': backup_file,
        'ids': ['test-skin', 'second-skin', 'imported-skin'],
        'overwrite': True,
    }).json()
    assert restored.get('success') and len(restored['data']['restored']) == 3, restored
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] == 'test-skin' and state['skin']['version'] == '1.0.2' and state['skin']['revision'] == 3, state
    style = session.get(f'{BASE_URL}{state["skin"]["style_url"]}')
    assert style.status_code == 200 and '1.0.2' in style.text, style.text
    assert len(os.listdir(backup_root)) == 2, os.listdir(backup_root)
    blocked = session.post(f'{BASE_URL}/api/skins/restore', json={
        'path': backup_file,
        'ids': ['test-skin'],
        'overwrite': False,
    }).json()
    assert blocked.get('success') is False and blocked.get('fail_code') == 'SKIN_ID_TAKEN', blocked
    missing = session.post(f'{BASE_URL}/api/skins/restore', json={
        'path': backup_file,
        'ids': ['missing-skin'],
        'overwrite': True,
    }).json()
    assert missing.get('success') is False and missing.get('fail_code') == 'SKIN_NOT_FOUND', missing

    print('--- 全部删除后重新导入归档 ---')
    for skin_id in ('second-skin', 'imported-skin', 'test-skin'):
        assert session.post(f'{BASE_URL}/api/skins/delete', json={'skin_id': skin_id}).json()['success']
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] is None, state
    reimported = session.post(
        f'{BASE_URL}/api/skins/import',
        files={'package': ('skins.zip', export_bytes, 'application/zip')},
    ).json()
    assert reimported.get('success') and reimported['data']['count'] == 2, reimported
    assert os.path.isfile(os.path.join(skins_dir, 'test-skin', 'skin.json'))
    assert os.path.isfile(os.path.join(skins_dir, 'second-skin', 'skin.json'))

    print('--- 关闭皮肤与删除 ---')
    assert session.post(f'{BASE_URL}/api/skins/activate', json={'skin_id': ''}).json()['success']
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] is None and state['skin'] is None, state
    assert session.post(f'{BASE_URL}/api/skins/activate', json={'skin_id': 'test-skin'}).json()['success']
    assert session.post(f'{BASE_URL}/api/skins/delete', json={'skin_id': 'test-skin'}).json()['success']
    assert not os.path.exists(os.path.join(skins_dir, 'test-skin'))
    state = session.post(f'{BASE_URL}/api/skins/state', json={}).json()['data']
    assert state['active'] is None, state

    session.post(f'{BASE_URL}/api/skill/auth/logout', json={}, headers={'Authorization': 'Bearer ' + token})


def zip_bytes_without_skin():
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, 'w') as zf:
        zf.writestr('style.css', 'body {}')
    return buf.getvalue()


if __name__ == '__main__':
    run_tests(test_skin_api)