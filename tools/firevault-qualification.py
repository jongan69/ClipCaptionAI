#!/usr/bin/env python3
"""Read-only FireVault qualification helper. Never starts a worker or enables transcription."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.request
from urllib.parse import urlsplit


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise RuntimeError('Redirect refused')


def sha(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def validate_origin(origin):
    value = urlsplit(origin or '')
    if (value.scheme != 'https' or not value.hostname or value.username or value.password
            or value.path not in ('', '/') or value.query or value.fragment):
        raise RuntimeError('Configure an HTTPS worker origin without credentials, path, query or fragment')
    try:
        value.port
    except ValueError as error:
        raise RuntimeError('Invalid worker port') from error
    return origin.rstrip('/')


def connection(args):
    origin = validate_origin(args.origin)
    token = Path(args.token_file).read_text().strip()
    opener = urllib.request.build_opener(
        urllib.request.HTTPSHandler(context=ssl.create_default_context(cafile=args.ca)), NoRedirect())

    def get(route, headers=None):
        request = urllib.request.Request(origin + '/api/worker/v1' + route,
                                        headers={'Authorization': 'Bearer ' + token, **(headers or {})})
        return opener.open(request, timeout=15)
    return get


def metadata(get, route):
    with get(route) as response:
        return json.load(response)


def download(args, get):
    manifest = metadata(get, '/qualification')
    reference = manifest['transcriptionReference']
    model = args.resource == 'model'
    digest = reference['modelSha256'] if model else reference['wavSha256']
    size = reference['modelBytes'] if model else reference['wavBytes']
    target = Path(args.output).expanduser()
    target.parent.mkdir(parents=True, exist_ok=True)
    part = Path(str(target) + '.part')
    if target.is_symlink() or part.is_symlink():
        raise RuntimeError('Symlink destination refused')
    if target.exists():
        if sha(target) != digest:
            raise RuntimeError('Existing destination differs; preserved')
        print('Existing file checksum verified')
        return
    offset = part.stat().st_size if part.exists() else 0
    if offset > size:
        raise RuntimeError('Partial file exceeds expected size; preserved')
    if shutil.disk_usage(target.parent).free < size - offset + 20 * 1024**3:
        raise RuntimeError('Keep at least 20 GiB free; download held')
    while offset < size:
        state = metadata(get, '/transfer-state')
        if not state['allowed']:
            raise RuntimeError('Transfer held: ' + str(state.get('reason')))
        end = min(offset + 262144, size) - 1
        started = time.monotonic()
        try:
            with get('/qualification/' + args.resource,
                     {'Range': f'bytes={offset}-{end}', 'If-Match': f'"{digest}"'}) as response:
                if response.status != 206 or response.headers.get('Content-Range') != f'bytes {offset}-{end}/{size}':
                    raise RuntimeError('Unexpected range response')
                if response.headers.get('ETag') != f'"{digest}"':
                    raise RuntimeError('Resource checksum header changed')
                data = response.read(262145)
        except urllib.error.HTTPError as error:
            if error.code == 429:
                time.sleep(1)
                continue
            raise RuntimeError(f'HTTP {error.code}; partial preserved') from error
        if len(data) != end - offset + 1:
            raise RuntimeError('Incomplete range; partial preserved')
        with os.fdopen(os.open(part, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600), 'ab') as output:
            output.write(data)
            output.flush()
            os.fsync(output.fileno())
        offset += len(data)
        print(f'{offset}/{size} bytes', flush=True)
        time.sleep(max(0, len(data) / max(1, state['maxBytesPerSecond']) - (time.monotonic() - started)))
    if sha(part) != digest:
        raise RuntimeError('Checksum mismatch; partial retained, not installed')
    part.rename(target)
    print('Checksum verified; resource ready. No worker settings changed.')


def normalized(text):
    return re.sub(r'[^\w\s]', '', text.casefold()).split()


def compare(args):
    saved = json.loads(Path(args.reference).read_text())
    reference = saved.get('transcriptionReference', saved)
    checks = {'sourceSha256': sha(args.source) == reference['sourceSha256'],
              'modelSha256': sha(args.model) == reference['modelSha256']}
    engine = subprocess.check_output([args.whisper, '--version'], stderr=subprocess.STDOUT, text=True).strip()
    checks['whisperVersion'] = engine == reference['whisperVersion']
    pcm = subprocess.check_output(['ffmpeg', '-nostdin', '-v', 'error', '-i', args.audio,
                                   '-map', '0:a:0', '-c:a', 'copy', '-f', 's16le', 'pipe:1'])
    checks['pcmSha256'] = hashlib.sha256(pcm).hexdigest() == reference['pcmS16leSha256']
    output = json.loads(Path(args.transcript).read_text())
    segments = [{'start': row['offsets']['from'] / 1000, 'end': row['offsets']['to'] / 1000,
                 'text': row['text'].strip()} for row in output['transcription']]
    expected = reference['segments']
    checks['normalizedText'] = normalized(' '.join(s['text'] for s in segments)) == normalized(' '.join(s['text'] for s in expected))
    checks['segmentTiming'] = len(segments) == len(expected) and all(
        abs(a['start'] - b['start']) <= .25 and abs(a['end'] - b['end']) <= .25
        for a, b in zip(segments, expected))
    print(json.dumps({'checks': checks, 'passed': all(checks.values()),
                      'productionTranscriptionEnabled': False}, indent=2))
    return 0 if all(checks.values()) else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--origin', default=os.environ.get('FIREVAULT_WORKER_URL'))
    parser.add_argument('--ca')
    parser.add_argument('--token-file')
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('status')
    commands.add_parser('reference')
    for name in ['verify', 'transfers']:
        endpoint = commands.add_parser(name)
        endpoint.add_argument('--job', required=True)
        if name == 'transfers':
            endpoint.add_argument('--after', type=int, default=0)
    fetch = commands.add_parser('download')
    fetch.add_argument('resource', choices=['model', 'audio'])
    fetch.add_argument('--output', required=True)
    check = commands.add_parser('compare')
    for name in ['reference', 'source', 'model', 'audio', 'transcript', 'whisper']:
        check.add_argument('--' + name, required=True)
    args = parser.parse_args()
    if args.command == 'compare':
        return compare(args)
    if not args.origin or not args.ca or not args.token_file:
        parser.error('Network commands require --origin (or FIREVAULT_WORKER_URL), --ca and --token-file')
    get = connection(args)
    if args.command == 'status':
        print(json.dumps({'transfer': metadata(get, '/transfer-state'),
                          'qualification': metadata(get, '/qualification')}, indent=2))
    elif args.command == 'reference':
        print(json.dumps(metadata(get, '/qualification'), indent=2))
    elif args.command in ['verify', 'transfers']:
        if not re.fullmatch(r'[a-zA-Z0-9-]{1,96}', args.job):
            raise RuntimeError('Invalid job identifier')
        action = 'verification' if args.command == 'verify' else 'transfers'
        suffix = '' if args.command == 'verify' else '?after=' + str(max(0, args.after))
        print(json.dumps(metadata(get, '/jobs/' + args.job + '/' + action + suffix), indent=2))
    else:
        download(args, get)
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, RuntimeError) as error:
        print(str(error), file=sys.stderr)
        sys.exit(1)
