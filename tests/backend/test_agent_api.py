import hashlib
import json
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from test_utils import run_tests
from common import BASE_URL


PROGRAM = 'pi'

# pi 的固定思考等级词汇表：7 级
FIXED_THINKING_LEVELS = 7


def _status(session):
    resp = session.post(f'{BASE_URL}/api/ai/agent/status')
    data = resp.json()
    assert data['success'] is True, data
    return data['agent']


def _detect(session):
    return session.post(f'{BASE_URL}/api/ai/agent/detect')


def _set_enabled(session, enabled):
    return session.post(f'{BASE_URL}/api/ai/agent/enable', json={'enabled': enabled})


def _user_id(session):
    return session.post(f'{BASE_URL}/api/system/info').json()['user']['id']


def _sessions_dir(root_path, user_id, space_id):
    """复刻后端 space::safe_name：非 ASCII 字母数字/`-_.` 换成 `_`、截断 60 字符，
    再拼内容哈希前 6 位防碰撞。会话由 pi 自持，测试要落地一个会话文件只能自己算路径。"""
    raw = f'{user_id}:{space_id}'
    cleaned = ''.join(
        ch if ch.isascii() and (ch.isalnum() or ch in '-_.') else '_' for ch in raw
    )[:60]
    digest = hashlib.sha256(raw.encode('utf-8')).hexdigest()
    workdir = os.path.dirname(root_path)
    return os.path.join(workdir, 'ai-agents', f'{cleaned}-{digest[:6]}', 'pi-sessions')


def _write_session(sessions_dir, stem, session_id, text='这本书第三章讲了什么'):
    os.makedirs(sessions_dir, exist_ok=True)
    path = os.path.join(sessions_dir, f'{stem}.jsonl')
    with open(path, 'w', encoding='utf-8') as f:
        f.write(json.dumps({'type': 'session', 'id': session_id}) + '\n')
        f.write(json.dumps({
            'type': 'message',
            'message': {'role': 'user', 'content': text},
        }) + '\n')
    return path


def test_agent_api(session, root_path):
    # ================================================================
    # 测试 1：状态概览（快照形态 + 重新读取状态）
    # ================================================================
    print('\n--- 测试 1：状态概览 / 重新读取状态 ---')

    # 概览只读快照，不现场探测：首次调用可能还是 detected=false
    started = time.time()
    agent = _status(session)
    status_ms = (time.time() - started) * 1000
    assert agent['name'], agent
    assert agent['program'] == PROGRAM, agent
    assert isinstance(agent['detected'], bool), agent
    assert isinstance(agent['installed'], bool), agent
    assert isinstance(agent['enabled'], bool), agent
    # 「还不知道」与「没装」必须能区分开
    if not agent['detected']:
        assert agent['installed'] is False, agent
    print(f'  概览耗时 {status_ms:.0f} ms，主程序 {agent["program"]}，已探测={agent["detected"]}')

    # 重新读取状态：忽略缓存强制探测，返回最新快照
    body = _detect(session).json()
    assert body['success'] is True, body
    assert body['agent']['detected'] is True, body
    assert isinstance(body['agent']['installed'], bool), body
    if body['agent']['installed']:
        assert body['agent']['version'], body

    # 重新读取的结果写回快照，再拉状态应当已是「已探测」
    agent = _status(session)
    assert agent['detected'] is True, agent
    installed = agent['installed']

    # 概览不得回退成现场探测：装没装、什么版本都取自快照，一旦又变成每次起进程，
    # 这个上限立刻会被打穿。
    started = time.time()
    _status(session)
    status_ms = (time.time() - started) * 1000
    assert status_ms < 1500, f'概览耗时 {status_ms:.0f} ms，疑似又在现场探测'

    # 固定词汇表必须给出候选，且形态为字符串数组
    levels = agent.get('fixed_thinking_levels')
    assert isinstance(levels, list) and len(levels) == FIXED_THINKING_LEVELS, levels
    assert all(isinstance(l, str) and l for l in levels), levels

    print(f'  本机已安装: {installed}')

    # ================================================================
    # 测试 2：启用 / 停用
    # ================================================================
    print('\n--- 测试 2：启用 / 停用 ---')

    body = _set_enabled(session, True).json()
    if installed:
        assert body['success'] is True, body
        assert _status(session)['enabled'] is True
    else:
        # 未安装不允许启用，避免出现「启用但不可用」的状态
        assert body['success'] is False, body
        assert body['fail_code'] == 'PI_NOT_INSTALLED', body
        assert _status(session)['enabled'] is False

    # ================================================================
    # 测试 3：停用后发送必须被拒
    # ================================================================
    print('\n--- 测试 3：停用后发送 ---')

    assert _set_enabled(session, False).json()['success'] is True
    assert _status(session)['enabled'] is False

    resp = session.post(f'{BASE_URL}/api/ai/chat/send', json={
        'space_id': 'chat', 'content': '你好',
    })
    assert resp.headers['Content-Type'].startswith('application/json'), resp.headers
    assert resp.json()['fail_code'] == 'PI_NOT_ENABLED', resp.json()

    # ================================================================
    # 测试 4：发送接口参数校验（都在起进程之前返回）
    # ================================================================
    print('\n--- 测试 4：发送参数校验 ---')

    resp = session.post(f'{BASE_URL}/api/ai/chat/send', json={
        'space_id': 'chat', 'content': '   ',
    })
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/chat/send', json={
        'space_id': '   ', 'content': '你好',
    })
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    # ================================================================
    # 测试 5：会话列表 / 历史 / 删除
    # ================================================================
    print('\n--- 测试 5：会话列表 / 历史 / 删除 ---')

    resp = session.post(f'{BASE_URL}/api/ai/session/list', json={'space_id': '   '})
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    # 从未对话过的空间：列表为空且不报错
    resp = session.post(f'{BASE_URL}/api/ai/session/list', json={'space_id': 'ebook:test-book'})
    body = resp.json()
    assert body['success'] is True, body
    assert body['sessions'] == [], body

    resp = session.post(f'{BASE_URL}/api/ai/session/history', json={
        'space_id': 'chat', 'session_id': '   ',
    })
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/session/history', json={
        'space_id': 'chat', 'session_id': 'no-such-session',
    })
    body = resp.json()
    assert body['success'] is False, body
    assert body['fail_code'] == 'PI_SESSION_NOT_FOUND', body

    # ---- 删除：落地两个会话文件，分别按「纯 uuid」与「整段文件名」删掉 ----
    space_id = 'ebook:session-delete-probe'
    sessions_dir = _sessions_dir(root_path, _user_id(session), space_id)
    short_id = 'aaaabbbb-1111-2222-3333-444455556666'
    full_stem = f'2026-09-25T05-40-02-438Z_{short_id}'
    short_path = _write_session(sessions_dir, full_stem, short_id)
    other_id = 'ccccdddd-5555-6666-7777-888899990000'
    other_stem = f'2026-09-25T06-10-00-000Z_{other_id}'
    other_path = _write_session(sessions_dir, other_stem, other_id, '换个话题再问一句')

    listed = session.post(f'{BASE_URL}/api/ai/session/list', json={'space_id': space_id}).json()
    assert listed['success'] is True, listed
    assert sorted(s['id'] for s in listed['sessions']) == sorted([short_id, other_id]), listed

    history = session.post(f'{BASE_URL}/api/ai/session/history', json={
        'space_id': space_id, 'session_id': short_id,
    }).json()
    assert history['success'] is True, history
    assert [m['content'] for m in history['messages']] == ['这本书第三章讲了什么'], history

    resp = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': space_id, 'session_id': '   ',
    })
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': space_id, 'session_id': 'no-such-session',
    })
    assert resp.json()['fail_code'] == 'PI_SESSION_NOT_FOUND', resp.json()
    # 目标不存在时不能顺手删掉别的会话
    assert os.path.exists(short_path) and os.path.exists(other_path)

    deleted = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': space_id, 'session_id': short_id,
    }).json()
    assert deleted['success'] is True, deleted
    assert not os.path.exists(short_path), '转写文件未被删除'

    deleted = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': space_id, 'session_id': other_stem,
    }).json()
    assert deleted['success'] is True, deleted
    assert not os.path.exists(other_path), '转写文件未被删除'

    # 再删一次：已不存在，回同一错误码，界面据此刷新列表
    resp = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': space_id, 'session_id': short_id,
    })
    assert resp.json()['fail_code'] == 'PI_SESSION_NOT_FOUND', resp.json()

    listed = session.post(f'{BASE_URL}/api/ai/session/list', json={'space_id': space_id}).json()
    assert listed['sessions'] == [], listed

    # 删除只限本空间：换个 space_id 删同一个 id 同样只是「找不到」
    resp = session.post(f'{BASE_URL}/api/ai/session/delete', json={
        'space_id': 'ebook:another-space', 'session_id': short_id,
    })
    assert resp.json()['fail_code'] == 'PI_SESSION_NOT_FOUND', resp.json()

    # ================================================================
    # 测试 6：工具桥鉴权（缺 token 必须拒绝）
    # ================================================================
    print('\n--- 测试 6：工具桥鉴权 ---')

    resp = session.post(f'{BASE_URL}/api/ai/tool/list')
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/tool/call', json={'name': 'list_chapters'})
    assert resp.json()['success'] is False, resp.json()
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/page_query_result', json={
        'request_id': '', 'data': 'x',
    })
    assert resp.json()['fail_code'] == 'PARAM_INVALID', resp.json()

    resp = session.post(f'{BASE_URL}/api/ai/page_query_result', json={
        'request_id': 'no-such-request', 'data': 'x',
    })
    assert resp.json()['fail_code'] == 'PAGE_QUERY_NOT_FOUND', resp.json()

    # ================================================================
    # 测试 7：模型清单（需要本机装有 pi）
    # ================================================================
    print('\n--- 测试 7：模型清单 ---')

    if not installed:
        print('  本机未安装 pi，跳过')
    else:
        resp = session.post(f'{BASE_URL}/api/ai/agent/models')
        body = resp.json()
        if body['success']:
            assert body['models'], '模型清单为空'
            ids = [m['id'] for m in body['models']]
            # 同一个 id 只能出现一次：界面上按 id 取值，重复项无法区分来源
            assert len(ids) == len(set(ids)), '模型清单出现重复 id'
            for model in body['models']:
                assert isinstance(model['id'], str) and model['id'], model
                levels = model.get('thinking_levels')
                if levels is not None:
                    assert isinstance(levels, list), model
                for key in ('group', 'note'):
                    if model.get(key) is not None:
                        assert isinstance(model[key], str) and model[key], model
            assert isinstance(body['cached_at'], int) and body['cached_at'] > 0, body
            print(f'  {len(body["models"])} 个模型，cached_at={body["cached_at"]}')
            # 第二次调用必须命中缓存（不再起进程）
            again = session.post(f'{BASE_URL}/api/ai/agent/models').json()
            assert again['success'] is True
            assert again['cached_at'] == body['cached_at'], '缓存未命中'

            body = session.post(f'{BASE_URL}/api/ai/agent/models/refresh').json()
            assert body['success'] is True, body
            assert body['models'], body
        else:
            # 枚举失败是允许的结果（pi 侧未登录、无网络等），但错误码必须是已知码
            assert body['fail_code'] == 'PI_MODEL_LIST_FAILED', body
            print(f'  枚举失败: {body}')

    # ================================================================
    # 测试 8：旧接口已下线
    # ================================================================
    print('\n--- 测试 8：旧接口已下线 ---')

    # 路由已移除的路径不会再有 API 处理器应答：非 GET 会因没有匹配路由而失去 JSON 响应
    # （回落到静态兜底或 404），据「不再是 JSON API 响应」判定下线。
    legacy = [
        '/api/ai/agent/list',
        '/api/ai/provider/presets',
        '/api/ai/provider/list',
        '/api/ai/provider/create',
        '/api/ai/chat/list',
        '/api/ai/chat/create',
        '/api/ai/chat/messages',
        '/api/user/set_ai_chat_path',
    ]
    for path in legacy:
        resp = session.post(f'{BASE_URL}{path}', json={})
        content_type = resp.headers.get('Content-Type', '')
        assert not content_type.startswith('application/json'), (path, resp.status_code, content_type)

    # 跑完收尾：装了就把开关恢复为启用，避免把开发实例留在停用状态
    if installed:
        _set_enabled(session, True)


if __name__ == '__main__':
    run_tests(test_agent_api)
