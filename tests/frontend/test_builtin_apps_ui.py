import base64
import json
import os
import subprocess
import sys
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from test_utils import run_frontend_test
from common import BASE_URL, FRONTEND_URL


def post_json(page, path, payload):
    resp = page.request.post(
        BASE_URL + path,
        data=json.dumps(payload),
        headers={'Content-Type': 'application/json'},
    )
    assert resp.ok, (path, resp.status, resp.text())
    return resp.json()


def bind(page, app_id, key, path):
    data = post_json(page, '/api/ai/apps/bindings/save', {
        'id': app_id,
        'bindings': [{'dir_key': key, 'path': path}],
    })
    assert data.get('success'), (app_id, data)


def bind_many(page, app_id, bindings):
    data = post_json(page, '/api/ai/apps/bindings/save', {'id': app_id, 'bindings': bindings})
    assert data.get('success'), (app_id, data)


def enable(page, app_id):
    data = post_json(page, '/api/ai/apps/enable', {'id': app_id, 'enabled': True})
    assert data.get('success'), (app_id, data)


def app_call(page, app_id, method, payload=None):
    data = post_json(page, f'/api/apps/{app_id}/{method}', payload or {})
    assert data.get('success'), (app_id, method, data)
    return data.get('data') or {}


def write_pdf(path):
    objects = [
        b'<< /Type /Catalog /Pages 2 0 R >>',
        b'<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>',
        b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 6 0 R >>',
        b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
        b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 7 0 R >>',
        b'<< /Length 44 >>\nstream\nBT /F1 24 Tf 72 700 Td (PDF PAGE ONE) Tj ET\nendstream',
        b'<< /Length 44 >>\nstream\nBT /F1 24 Tf 72 700 Td (PDF PAGE TWO) Tj ET\nendstream',
    ]
    data = bytearray(b'%PDF-1.4\n')
    offsets = [0]
    for index, obj in enumerate(objects, start=1):
        offsets.append(len(data))
        data.extend(f'{index} 0 obj\n'.encode())
        data.extend(obj)
        data.extend(b'\nendobj\n')
    xref = len(data)
    data.extend(f'xref\n0 {len(objects) + 1}\n'.encode())
    data.extend(b'0000000000 65535 f \n')
    for offset in offsets[1:]:
        data.extend(f'{offset:010d} 00000 n \n'.encode())
    data.extend(f'trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n'.encode())
    with open(path, 'wb') as f:
        f.write(data)


def write_epub(path):
    with zipfile.ZipFile(path, 'w') as zf:
        zf.writestr('mimetype', 'application/epub+zip', compress_type=zipfile.ZIP_STORED)
        zf.writestr('META-INF/container.xml', '''<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>''')
        zf.writestr('OEBPS/content.opf', '''<?xml version="1.0" encoding="utf-8"?>
<package version="2.0" xmlns="http://www.idpf.org/2007/opf" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>EPUB 自测</dc:title><dc:identifier id="bookid">demo</dc:identifier></metadata>
  <manifest><item id="chap1" href="chapter1.xhtml" media-type="application/xhtml+xml"/></manifest>
  <spine><itemref idref="chap1"/></spine>
</package>''')
        zf.writestr('OEBPS/chapter1.xhtml', '''<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>第一章</title></head>
<body><h1>第一章 EPUB</h1><p>这是 EPUB 章节正文。</p></body></html>''', compress_type=zipfile.ZIP_DEFLATED)


def write_yjs_state(path, content):
    script = '''
const fs = require('fs');
const Y = require('yjs');
const doc = new Y.Doc();
doc.getText('content').insert(0, process.argv[1]);
fs.writeFileSync(process.argv[2], Buffer.from(Y.encodeStateAsUpdate(doc)));
'''
    frontend_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'frontend')
    subprocess.run(['node', '-e', script, content, path], cwd=frontend_dir, check=True)


def write_legacy_vault(path, password):
    script = r'''
const crypto = require('crypto');
const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const salt = Buffer.from(input.salt, 'base64');
const derived = crypto.pbkdf2Sync(input.password, salt, input.rounds, 48, 'sha256');
const key = derived.subarray(0, 32);
const encKey = crypto.createHmac('sha256', key).update('VAULT_ENC_KEY').digest();
const macKey = crypto.createHmac('sha256', key).update('VAULT_MAC_KEY').digest();
function encrypt(k, iv, text) {
  const cipher = crypto.createCipheriv('aes-256-cbc', k, iv);
  return Buffer.concat([cipher.update(Buffer.from(text, 'utf8')), cipher.final()]);
}
const sigIv = crypto.randomBytes(16);
const dataIv = crypto.randomBytes(16);
const signature = encrypt(encKey, sigIv, 'BROOKFILE_PASSWORD_VERIFY');
const data = encrypt(encKey, dataIv, JSON.stringify(input.data));
const mac = crypto.createHmac('sha256', macKey).update(Buffer.concat([dataIv, data])).digest();
process.stdout.write(JSON.stringify({
  version: 1,
  salt: input.salt,
  rounds: input.rounds,
  signature_iv: sigIv.toString('base64'),
  data_iv: dataIv.toString('base64'),
  signature: signature.toString('base64'),
  data: data.toString('base64'),
  data_mac: mac.toString('base64')
}));
'''
    payload = {
        'password': password,
        'salt': 'MDEyMzQ1Njc4OWFiY2RlZg==',
        'rounds': 100000,
        'data': {
            'folders': [],
            'passwords': [{
                'id': 'legacy-1',
                'folder_id': None,
                'title': '旧版条目',
                'username': 'legacy-user',
                'password': 'legacy-password',
                'remark': '旧版密文迁移验证',
                'created_at': '2026-01-01T00:00:00.000Z',
                'updated_at': '2026-01-01T00:00:00.000Z',
            }],
        },
    }
    result = subprocess.run(['node', '-e', script], input=json.dumps(payload), capture_output=True, text=True, check=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write(result.stdout)


def test_builtin_apps_ui(page, agent, root_path, workdir):
    errors = []
    old_api_hits = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.on('console', lambda msg: errors.append('console: ' + msg.text + ' @ ' + msg.location.get('url', '')) if msg.type == 'error' and '/api/system/logo' not in msg.location.get('url', '') and 'Permissions policy violation: unload' not in msg.text else None)
    def track_old_api(req):
        if req.frame == page.main_frame:
            return
        if any(part in req.url for part in ('/api/ebook', '/api/notebook', '/api/vault', '/api/file')):
            old_api_hits.append(req.url)
    page.on('request', track_old_api)

    page.goto(FRONTEND_URL + '/apps/manage')
    page.evaluate("() => localStorage.setItem('locale', 'zh')")
    page.goto(FRONTEND_URL + '/apps/manage')
    page.locator('.app-card').filter(has_text='云笔记').wait_for(timeout=20000)
    card = page.locator('.app-card').filter(has_text='云笔记')
    assert 'off' in (card.get_attribute('class') or '').split(), '内置应用首次出现应默认停用'
    assert card.locator('.tag').filter(has_text='待设置').count() == 1
    card.locator('.el-button').filter(has_text='设置').click()
    drawer = page.get_by_role('dialog', name='设置')
    drawer.wait_for(timeout=10000)
    assert card.locator('.tag').filter(has_text='设置已完成').count() == 0, '未绑定目录时不能显示已设置'
    drawer.locator('.el-button').filter(has_text='取消').click()
    page.wait_for_timeout(500)
    assert '/apps' in page.url
    card.click()
    page.wait_for_timeout(500)
    assert page.get_by_role('dialog', name='设置').count() == 0, '停用状态下点击卡片不应进入应用'
    assert '/apps' in page.url

    for name in ('notes', 'vault', 'library/books', 'schedule'):
        os.makedirs(os.path.join(root_path, name), exist_ok=True)

    bind(page, 'notes', 'notes', 'notes')
    bind(page, 'passwords', 'vault', 'vault')
    bind(page, 'schedule', 'data', 'schedule')
    bind_many(page, 'ebooks', [
        {'dir_key': 'library', 'path': 'library'},
        {'dir_key': 'books', 'path': 'library/books'},
    ])
    for app_id in ('notes', 'passwords', 'ebooks', 'schedule'):
        enable(page, app_id)

    page.goto(FRONTEND_URL + '/files')
    page.wait_for_timeout(1000)
    page.locator('.sidebar .nav-item').filter(has_text='电子书').click()
    page.wait_for_selector('.runner-full', timeout=20000)
    assert '/files' in page.url, '全屏应用应以覆盖层打开，不能切换当前路由'
    assert page.locator('.runner-toolbar .toolbar-left .el-button').filter(has_text='关闭').count() == 1
    page.locator('.runner-toolbar .toolbar-left .el-button').filter(has_text='关闭').click()
    page.wait_for_timeout(1000)
    assert '/files' in page.url, '关闭全屏应用后应回到进入前的位置'
    assert page.locator('.runner-full').count() == 0

    app_call(page, 'notes', 'notebookCreate', {'path': 'test', 'name': '测试笔记', 'description': '', 'encrypted': False})
    app_call(page, 'notes', 'noteSave', {'notebookId': 'test', 'path': 'hello.md', 'content': '# 你好\n\n这是独立云笔记应用的自测。'})
    app_call(page, 'notes', 'noteSave', {'notebookId': 'test', 'path': 'other.md', 'content': '# 其他\n\n切换笔记测试。'})
    write_yjs_state(os.path.join(root_path, 'notes', 'test', 'hello.yjs'), '# 你好\n\n这是 Yjs 协作状态。')

    with open(os.path.join(root_path, 'library', 'books', 'sample.txt'), 'w', encoding='utf-8') as f:
        f.write('第一回 测试\n\n' + '这是电子书正文。\n' * 200)
    with open(os.path.join(root_path, 'library', 'books', 'added.txt'), 'w', encoding='utf-8') as f:
        f.write('新增书籍\n\n' + '这是通过添加书籍入口加入的正文。\n' * 50)
    with open(os.path.join(root_path, 'library', 'books', 'unsupported.jpg'), 'wb') as f:
        f.write(b'not a book')
    write_epub(os.path.join(root_path, 'library', 'books', 'demo.epub'))
    write_pdf(os.path.join(root_path, 'library', 'books', 'sample.pdf'))
    write_legacy_vault(os.path.join(root_path, 'vault', 'legacy.vault'), 'legacy-pass-123')
    app_call(page, 'passwords', 'vaultImport', {'file_path': 'legacy.vault', 'name': 'legacy'})

    added = app_call(page, 'ebooks', 'shelfAdd', {'items': [{'path': 'sample.txt'}, {'path': 'demo.epub'}, {'path': 'sample.pdf'}]})
    assert len(added['added']) == 3, added
    for _ in range(40):
        progress = app_call(page, 'ebooks', 'scanProgress', {'batchId': added['batch_id']})
        if not progress['is_running']:
            break
        page.wait_for_timeout(500)

    page.goto(FRONTEND_URL + '/')
    page.evaluate("() => localStorage.setItem('locale', 'zh')")
    page.goto(FRONTEND_URL + '/apps/ebooks/full')
    page.wait_for_selector('.runner-toolbar', timeout=20000)
    page.wait_for_selector('iframe.runner-iframe', timeout=20000)
    assert page.locator('.runner-toolbar').is_visible(), 'full 模式也必须显示标题栏'
    frame = page.frame_locator('iframe.runner-iframe')
    frame.locator('.ebooks-container').wait_for(timeout=20000)
    frame.locator('.shelf-toolbar .el-button').filter(has_text='添加书籍').click()
    frame.locator('.el-dropdown-menu__item').filter(has_text='从网盘选择文件').click()
    frame.locator('.picker-dialog .picker-entry').filter(has_text='added').wait_for(timeout=20000)
    assert frame.locator('.picker-dialog .picker-entry').filter(has_text='unsupported').count() == 0, '文件选择器应只显示 pdf/txt/epub'
    frame.locator('.picker-dialog .picker-entry').filter(has_text='added').click()
    frame.locator('.book-card').filter(has_text='added').wait_for(timeout=20000)
    frame.locator('.book-card').filter(has_text='demo').first.click()
    frame.locator('.reader-footer').wait_for(timeout=20000)
    frame.locator('.epub-stage').wait_for(timeout=20000)
    frame.locator('.reader-body').evaluate('el => el.click()')
    page.wait_for_timeout(300)
    assert 'chrome-hidden' in (page.locator('.runner-toolbar').get_attribute('class') or ''), '点击阅读区应同时隐藏宿主标题栏'
    assert 'chrome-hidden' in (frame.locator('.reader-footer').get_attribute('class') or ''), '点击阅读区应同时隐藏底部栏'
    frame.locator('.reader-body').evaluate('el => el.click()')
    page.wait_for_timeout(300)
    assert page.locator('.runner-toolbar').is_visible(), '再次点击阅读区应恢复宿主标题栏'
    assert 'chrome-hidden' not in (frame.locator('.reader-footer').get_attribute('class') or '')
    page.locator('.runner-toolbar .toolbar-right .el-button').filter(has_text='设置').wait_for(timeout=10000)
    assert frame.locator('.reader-toolbar').count() == 0, '顶部旧工具栏应迁到宿主'
    for text in ('返回', '书签', '全屏', '笔记', '设置'):
        assert page.locator('.runner-toolbar .toolbar-right .el-button').filter(has_text=text).count() >= 1, text
    right_buttons = page.locator('.runner-toolbar .toolbar-right .el-button')
    assert right_buttons.count() >= 2
    assert right_buttons.nth(1).evaluate("el => getComputedStyle(el).marginLeft") == '0px', '顶部按钮之间不应有额外间距'
    page.locator('.runner-toolbar .toolbar-right .el-button').filter(has_text='设置').click()
    frame.locator('.settings-panel').wait_for(timeout=10000)
    page.locator('.runner-toolbar .toolbar-right .el-button').filter(has_text='全屏').click()
    page.wait_for_timeout(1000)
    assert 'runner-full' in page.evaluate('() => document.fullscreenElement && document.fullscreenElement.className')
    page.locator('.runner-toolbar .toolbar-right .el-button').filter(has_text='返回').click()
    frame.locator('.book-card').filter(has_text='demo').wait_for(timeout=10000)

    page.evaluate('() => document.fullscreenElement && document.exitFullscreen ? document.exitFullscreen() : null')
    page.wait_for_timeout(300)
    page.set_viewport_size({'width': 390, 'height': 844})
    page.goto(FRONTEND_URL + '/apps/ebooks/full')
    page.wait_for_selector('.runner-toolbar', timeout=20000)
    page.locator('.runner-toolbar .toolbar-title').filter(has_text='电子书').wait_for(timeout=10000)
    assert page.locator('.runner-toolbar .toolbar-title').count() == 1, '移动端全屏标题栏应显示标题文字'
    assert page.locator('.runner-toolbar .toolbar-title').inner_text().strip() == '电子书'
    assert page.locator('.runner-toolbar .toolbar-label').count() == 0, '移动端全屏标题栏按钮不应显示文字'
    assert page.locator('.runner-toolbar .toolbar-left .el-button').count() == 2
    frame = page.frame_locator('iframe.runner-iframe')
    frame.locator('.book-card').filter(has_text='demo').first.click()
    frame.locator('.reader-footer').wait_for(timeout=20000)
    page.locator('.runner-toolbar .toolbar-right .el-button').first.wait_for(timeout=10000)
    assert page.locator('.runner-toolbar .toolbar-label').count() == 0, '移动端阅读器动作按钮不应显示文字'
    assert page.locator('.runner-toolbar').evaluate('el => el.scrollWidth <= el.clientWidth + 1'), '移动端标题栏不应横向溢出'
    page.set_viewport_size({'width': 1280, 'height': 720})

    for width, height, label in ((1024, 600, '平板'), (390, 600, '手机')):
        page.set_viewport_size({'width': width, 'height': height})
        page.goto(FRONTEND_URL + '/apps/schedule')
        page.wait_for_selector('iframe.runner-iframe', timeout=20000)
        frame = page.frame_locator('iframe.runner-iframe')
        frame.locator('.schedule-app').wait_for(timeout=20000)
        body = frame.locator('.app-body')
        metrics = body.evaluate("el => ({ overflow: getComputedStyle(el).overflowY, scroll: el.scrollHeight, client: el.clientHeight })")
        assert metrics['overflow'] in ('auto', 'scroll'), (label, metrics)
        assert metrics['scroll'] > metrics['client'], (label, '日程内容应可纵向滚动', metrics)
        last_cell = frame.locator('.day-cell').last
        last_cell.scroll_into_view_if_needed()
        last_cell.click()
        page.wait_for_timeout(300)
        assert frame.locator('.day-cell.selected').count() == 1, (label, '滚动到底部后日期格应可点击')
        frame.locator('.new-event-button').click()
        frame.locator('.event-dialog').wait_for(timeout=10000)
        time_box = frame.locator('.time-control').bounding_box()
        assert time_box and time_box['height'] > 0, (label, '编辑日程应显示具体时间输入框', time_box)
        frame.locator('.event-dialog .icon-button').click()
        body.evaluate("el => el.scrollTop = el.scrollHeight")
        page.wait_for_timeout(200)
        visible_bottom = body.evaluate("el => el.getBoundingClientRect().bottom")
        panel_bottom = frame.locator('.day-panel').evaluate("el => el.getBoundingClientRect().bottom")
        assert panel_bottom <= visible_bottom + 2, (label, '日程底部应能滚动到视口内', panel_bottom, visible_bottom)
    page.set_viewport_size({'width': 1280, 'height': 720})

    page.goto(FRONTEND_URL + '/apps/notes')
    page.wait_for_selector('iframe.runner-iframe', timeout=20000)
    assert page.locator('.runner-toolbar').count() == 0, '局部模式不应再有独立的 runner 标题栏'
    assert page.locator('.header .runner-page-title').inner_text().strip() == '云笔记', '局部模式标题应只显示应用名'
    frame = page.frame_locator('iframe.runner-iframe')
    frame.locator('.notes-container').wait_for(timeout=20000)
    frame.locator('body').evaluate("() => window.parent.postMessage({ type: 'bf:chrome-actions', actions: [{ id: 'probe', label: '自定义操作', icon: 'star' }] }, window.location.origin)")
    page.locator('.header .runner-header-actions .el-button').filter(has_text='自定义操作').wait_for(timeout=10000)
    assert page.locator('.header .runner-header-actions .el-button').filter(has_text='自定义操作').evaluate("el => getComputedStyle(el).marginLeft") == '0px'
    frame.locator('body').evaluate("() => window.parent.postMessage({ type: 'bf:chrome-actions', actions: [] }, window.location.origin)")
    frame.locator('.el-tree-node__content').first.click()
    frame.locator('.tree-node').filter(has_text='测试笔记').first.click()
    frame.locator('.tree-node').filter(has_text='hello').first.click()
    frame.locator('.editor-container').wait_for(timeout=10000)
    frame.locator('.cm-content').filter(has_text='Yjs 协作状态').wait_for(timeout=10000)
    assert frame.locator('.auto-sync-switch.is-checked').count() == 1, '云笔记默认应开启实时同步'
    assert frame.locator('.save-status').filter(has_text='已同步').count() == 1, '实时同步连接后应显示已同步'
    post_json(page, '/api/apps/notes/quickNoteSelect', {'notebookId': 'test', 'path': 'hello.md'})
    page.wait_for_timeout(500)
    frame.locator('.auto-sync-switch').click()
    frame.locator('.el-message').filter(has_text='笔记已被小部件使用，无法关闭').wait_for(timeout=5000)
    assert frame.locator('.auto-sync-switch.is-checked').count() == 1, '被小部件引用的笔记不应关闭实时同步'
    post_json(page, '/api/apps/notes/quickNoteClear', {})
    page.wait_for_timeout(500)
    frame.locator('.auto-sync-switch').click()
    page.wait_for_timeout(800)
    assert frame.locator('.auto-sync-switch.is-checked').count() == 0, '取消小部件引用后应可关闭实时同步'
    assert 'Yjs 协作状态' in frame.locator('.cm-content').inner_text(), '关闭实时同步后编辑器内容不应丢失'
    assert 'Yjs 协作状态' in frame.locator('.preview-container').inner_text(), '关闭实时同步后预览内容不应丢失'
    for _ in range(20):
        flushed = post_json(page, '/api/apps/notes/noteRead', {'notebookId': 'test', 'path': 'hello.md'})
        if 'Yjs 协作状态' in ((flushed.get('data') or {}).get('content') or ''):
            break
        page.wait_for_timeout(200)
    assert 'Yjs 协作状态' in ((flushed.get('data') or {}).get('content') or ''), '关闭实时同步时应将最新内容落盘到笔记'
    frame.locator('.tree-node').filter(has_text='other').first.click()
    frame.locator('.note-title').filter(has_text='other').wait_for(timeout=10000)
    frame.locator('.tree-node').filter(has_text='hello').first.click()
    frame.locator('.cm-content').filter(has_text='Yjs 协作状态').wait_for(timeout=10000)
    frame.locator('.auto-sync-switch').click()
    page.wait_for_timeout(1000)
    assert frame.locator('.auto-sync-switch.is-checked').count() == 1, '重新开启实时同步后开关应保持开启'
    assert 'Yjs 协作状态' in frame.locator('.cm-content').inner_text(), '开启实时同步后编辑器内容不应丢失'
    assert 'Yjs 协作状态' in frame.locator('.preview-container').inner_text(), '开启实时同步后预览内容不应丢失'
    frame.locator('.cm-content').click()
    page.keyboard.press('End')
    page.keyboard.type('X')
    assert page.locator('.header .embedded-title .el-button').filter(has_text='关闭').count() == 0, '快捷方式进入的局部应用不应显示关闭按钮'
    assert '/apps/notes' in page.url

    page.set_viewport_size({'width': 390, 'height': 844})
    page.goto(FRONTEND_URL + '/apps/notes')
    page.wait_for_selector('.mobile-header', timeout=20000)
    assert page.locator('.mobile-title').count() == 1, '移动端局部应用标题栏应显示标题文字'
    assert page.locator('.mobile-title').inner_text().strip() == '云笔记'
    frame = page.frame_locator('iframe.runner-iframe')
    frame.locator('.notes-container').wait_for(timeout=20000)
    frame.locator('body').evaluate("() => window.parent.postMessage({ type: 'bf:chrome-title-visible', visible: false }, window.location.origin)")
    page.wait_for_timeout(300)
    assert page.locator('.mobile-header').count() == 0, '隐藏标题栏后移动端头部应消失'
    frame.locator('body').evaluate("() => window.parent.postMessage({ type: 'bf:chrome-title-visible', visible: true }, window.location.origin)")
    page.wait_for_timeout(300)
    assert page.locator('.mobile-header').is_visible(), '显示标题栏后移动端头部应恢复'
    page.set_viewport_size({'width': 1280, 'height': 720})

    page.goto(FRONTEND_URL + '/apps/passwords')
    page.wait_for_selector('iframe.runner-iframe', timeout=20000)
    frame = page.frame_locator('iframe.runner-iframe')
    frame.locator('.passwords-container').wait_for(timeout=20000)
    assert '密码库' in page.locator('.header .runner-page-title').inner_text()
    frame.locator('.vault-panel .el-tree-node__content').filter(has_text='legacy').first.click()
    frame.locator('.el-dialog:visible input[type="password"]').fill('legacy-pass-123')
    frame.locator('.el-dialog:visible .el-button--primary').last.click()
    frame.locator('.el-table').wait_for(timeout=10000)
    assert '旧版条目' in frame.locator('body').inner_text()

    for old_path in ('/notes', '/passwords', '/ebooks', '/ebooks/read/demo'):
        page.goto(FRONTEND_URL + old_path)
        page.wait_for_timeout(400)
        assert old_path not in page.url, (old_path, page.url)

    page.route('**/api/ai/apps/list', lambda route: route.fulfill(json={'success': True, 'data': {'items': [], 'prefs': []}}))
    page.goto(FRONTEND_URL + '/apps/manage')
    page.locator('.apps-empty').wait_for(timeout=10000)
    assert '没有可用的应用' in page.locator('.apps-empty').inner_text()
    assert page.locator('.apps-empty .el-button').count() == 0, '空状态不应引导到 AI 接入指南'

    install = page.request.get(FRONTEND_URL + '/ai/skill')
    assert install.status == 200
    assert install.headers.get('content-type', '').startswith('text/markdown')
    assert './SKILL.md' in install.text() and './cli.py' in install.text()
    assert 'APP.md' not in install.text()
    assert '<html' not in install.text().lower(), '安装文档必须是 markdown 而不是前端页面'

    assert not errors, errors
    assert not old_api_hits, old_api_hits


if __name__ == '__main__':
    run_frontend_test(test_builtin_apps_ui)
