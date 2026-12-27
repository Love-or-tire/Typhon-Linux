#!/usr/bin/env python3
"""Antigravity as on a Mac: its tool bar leaves room for the desktop's red / yellow / green buttons.

Google's app has that room (88 px) on macOS only. On Linux it puts its tool bar under the desktop's buttons and
draws three more on the right. Four small changes in its app.asar; the file it came with is kept beside it.

  antigravity-titlebar.py [--undo] [APP_DIR ...]    default: ~/Antigravity and /opt/antigravity
Run again after an update of the app. It takes effect when Antigravity is started anew.
"""
import hashlib, json, os, struct, sys

MARK = '/* TYPHON-TITLEBAR */'
KEPT = 'app.asar.typhon-orig'
CSS = ('.absolute.left-0.top-0.z-50.flex.items-center.shrink-0{padding-left:80px!important}'
       '[data-testid=custom-window-controls]{display:none!important}'
       '[data-testid=window-controls-reserve]{width:8px!important}'
       '[data-testid=legacy-window-controls-reserve]{width:0!important}')
EDITS = {
    # every window without the buttons Chromium draws, whatever Google's switch says
    'dist/utils.js': [
        ('    return (!isMacOS() &&\n        readSyncedBooleanFlag(constants_1.CUSTOM_WINDOW_CONTROLS_FLAG, storageManager));',
         f'    return !isMacOS(); {MARK}'),
        ('const customWindowControls = !isSshWindow && isCustomWindowControlsEnabled(storageManager);',
         'const customWindowControls = isCustomWindowControlsEnabled(storageManager);')],
    # the loading and "disconnected" screens
    'dist/customWindowControls.js': [
        ('function windowControlsHtml(foregroundColor, hrefFor) {',
         f"function windowControlsHtml(foregroundColor, hrefFor) {{\n    return {{ style: '', markup: '' }}; {MARK}")],
    'dist/preload.js': [
        ('// Not SSH windows: no built-in browser tabs;',
         f'if (hasCustomWindowControls) {{ {MARK}\n    electron_1.webFrame.insertCSS({json.dumps(CSS)});\n}}\n'
         '// Not SSH windows: no built-in browser tabs;')],
}


def read(path):
    with open(path, 'rb') as f:
        _, size, _, length = struct.unpack('<4I', f.read(16))
        head = json.loads(f.read(length))
        f.seek(8 + size)
        return head, f.read()


def node(head, path):
    for part in path.split('/'):
        head = head['files'][part]
    return head


def patch(app):
    asar = os.path.join(app, 'resources', 'app.asar')
    kept = os.path.join(app, 'resources', KEPT)
    head, body = read(asar)
    done = [MARK in text(head, body, p) for p in EDITS]
    if all(done):
        return 'already done'
    if any(done):
        raise ValueError('half changed, run with --undo first')
    for path, edits in EDITS.items():
        new = text(head, body, path)
        for old, by in edits:
            if new.count(old) != 1:
                raise ValueError(f'this version is not known ({path}), nothing changed')
            new = new.replace(old, by)
        data = new.encode()
        at = node(head, path)
        at['offset'], at['size'] = str(len(body)), len(data)
        if 'integrity' in at:
            block = at['integrity']['blockSize']
            at['integrity'].update(hash=hashlib.sha256(data).hexdigest(), blocks=[
                hashlib.sha256(data[i:i + block]).hexdigest() for i in range(0, len(data), block)])
        body += data
    raw = json.dumps(head, separators=(',', ':'), ensure_ascii=False).encode()
    pad = -len(raw) % 4
    whole = struct.pack('<4I', 4, len(raw) + pad + 8, len(raw) + pad + 4, len(raw)) + raw + b'\0' * pad + body
    was = os.stat(asar)
    # A new file under the old name: a running Antigravity keeps the one it has open.
    with open(asar + '.new', 'wb') as f:
        f.write(whole)
        f.flush()
        os.fsync(f.fileno())
    os.chmod(asar + '.new', was.st_mode & 0o777)
    os.replace(asar, kept)
    os.replace(asar + '.new', asar)
    return 'done'


def text(head, body, path):
    at = node(head, path)
    return body[int(at['offset']):int(at['offset']) + at['size']].decode()


def undo(app):
    kept = os.path.join(app, 'resources', KEPT)
    if not os.path.exists(kept):
        return 'nothing to undo'
    os.replace(kept, os.path.join(app, 'resources', 'app.asar'))
    return 'as it came'


def main(args):
    act = undo if '--undo' in args else patch
    apps = [a for a in args if a != '--undo'] or [os.path.expanduser('~/Antigravity'), '/opt/antigravity']
    failed = 0
    for app in apps:
        if not os.path.exists(os.path.join(app, 'resources', 'app.asar')):
            continue
        try:
            print(f'{app}: {act(app)}')
        except (ValueError, KeyError, OSError) as e:
            failed = 1
            print(f'{app}: {e}', file=sys.stderr)
    return failed


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
