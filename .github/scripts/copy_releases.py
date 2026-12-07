#!/usr/bin/env python3
"""Copies every published release of Wren's source repo into the public releases repo.

Used by .github/workflows/releases-repo.yml. Environment:
  SOURCE_REPO / SOURCE_TOKEN   e.g. leangvakhim/wren and the workflow's GITHUB_TOKEN
  RELEASE_REPO / TARGET_TOKEN  e.g. leangvakhim/wren-releases and RELEASES_TOKEN

For each published vX.Y.Z release (oldest first):
  - missing in the target: created as a DRAFT, files uploaded, then published, so
    a half-copied release is never visible;
  - already there: only missing files are uploaded (safe to run again).
The original publish date goes into the notes as <!-- wren-published: YYYY-MM-DD -->
(the website shows it; GitHub would show the copy date). latest.json is uploaded
last, with its download links rewritten to the target repo's files. Finally the
newest version in the target is marked "latest". Standard library only.
"""
import json
import os
import re
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

API = 'https://api.github.com'
UPLOADS = 'https://uploads.github.com'
SOURCE = os.environ['SOURCE_REPO']
TARGET = os.environ['RELEASE_REPO']
TOKENS = {SOURCE: os.environ['SOURCE_TOKEN'], TARGET: os.environ['TARGET_TOKEN']}
VERSION = re.compile(r'^v(\d+)\.(\d+)\.(\d+)$')
MARKER = re.compile(r'<!-- wren-published: \d{4}-\d{2}-\d{2} -->')


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


plain = urllib.request.build_opener()
no_redirect = urllib.request.build_opener(NoRedirect)


def auth(repo):
    # No token = anonymous (public repos only; handy for trying the script locally).
    return {'Authorization': f'Bearer {TOKENS[repo]}'} if TOKENS[repo] else {}


def request(repo, method, url, body=None, headers=None, raw=False):
    """A GitHub API call with the token for `repo`; JSON in and out unless raw."""
    h = auth(repo) | {
        'Accept': 'application/vnd.github+json',
        'X-GitHub-Api-Version': '2022-11-28',
        'User-Agent': 'wren-copy-releases',
    }
    h.update(headers or {})
    data = body if raw or body is None else json.dumps(body).encode()
    if data is not None and not raw:
        h['Content-Type'] = 'application/json'
    for attempt in range(4):
        try:
            with plain.open(urllib.request.Request(url, data=data, method=method, headers=h), timeout=600) as r:
                text = r.read()
                return json.loads(text) if text else None
        except urllib.error.HTTPError as e:
            detail = e.read().decode(errors='replace')[:500]
            if e.code >= 500 and attempt < 3:
                time.sleep(5 * (attempt + 1))
                continue
            sys.exit(f'::error::{method} {url} -> {e.code}: {detail}')
        except (urllib.error.URLError, TimeoutError) as e:
            if attempt < 3:
                time.sleep(5 * (attempt + 1))
                continue
            sys.exit(f'::error::{method} {url} -> {e}')


def releases(repo):
    out, page = [], 1
    while True:
        batch = request(repo, 'GET', f'{API}/repos/{repo}/releases?per_page=100&page={page}')
        out += batch
        if len(batch) < 100:
            return out
        page += 1


def assets(repo, release_id):
    out, page = [], 1
    while True:
        batch = request(repo, 'GET', f'{API}/repos/{repo}/releases/{release_id}/assets?per_page=100&page={page}')
        out += batch
        if len(batch) < 100:
            return out
        page += 1


def download(repo, asset, path):
    """Downloads an asset. GitHub answers with a redirect to signed storage, which
    must be fetched WITHOUT the token (it refuses a second kind of auth)."""
    url = f"{API}/repos/{repo}/releases/assets/{asset['id']}"
    req = urllib.request.Request(url, headers=auth(repo) | {
        'Accept': 'application/octet-stream',
        'User-Agent': 'wren-copy-releases',
    })
    for attempt in range(4):
        try:
            try:
                r = no_redirect.open(req, timeout=600)
            except urllib.error.HTTPError as e:
                if e.code not in (301, 302, 303, 307, 308):
                    raise
                r = plain.open(urllib.request.Request(e.headers['Location'], headers={'User-Agent': 'wren-copy-releases'}), timeout=600)
            with r, open(path, 'wb') as f:
                while chunk := r.read(1 << 20):
                    f.write(chunk)
            if os.path.getsize(path) != asset['size']:
                raise OSError(f"size {os.path.getsize(path)} != {asset['size']}")
            return
        except (urllib.error.URLError, OSError, TimeoutError) as e:
            if attempt == 3:
                sys.exit(f"::error::download {asset['name']} failed: {e}")
            time.sleep(5 * (attempt + 1))


def upload(release_id, name, data, content_type):
    url = f'{UPLOADS}/repos/{TARGET}/releases/{release_id}/assets?name={urllib.parse.quote(name)}'
    return request(TARGET, 'POST', url, body=data, raw=True,
                   headers={'Content-Type': content_type or 'application/octet-stream'})


def rewrite_latest_json(text, source_assets, target_assets):
    """Points latest.json's download links at the target repo's copies of the same files."""
    by_id = {str(a['id']): a['name'] for a in source_assets}
    by_name = {a['name']: a['id'] for a in target_assets}

    def asset_url(m):
        name = by_id.get(m.group(1))
        if name not in by_name:
            sys.exit(f'::error::latest.json links to asset {m.group(1)}, which has no copy in {TARGET}')
        return f'{API}/repos/{TARGET}/releases/assets/{by_name[name]}'

    text = re.sub(rf'{re.escape(API)}/repos/{re.escape(SOURCE)}/releases/assets/(\d+)', asset_url, text)
    return text.replace(f'https://github.com/{SOURCE}/releases/download/',
                        f'https://github.com/{TARGET}/releases/download/')


def key(release):
    return tuple(int(x) for x in VERSION.match(release['tag_name']).groups())


def main():
    source = sorted((r for r in releases(SOURCE)
                     if not r['draft'] and not r['prerelease'] and VERSION.match(r['tag_name'] or '')), key=key)
    target = {r['tag_name']: r for r in releases(TARGET)}
    print(f'{len(source)} published releases in {SOURCE}; {len(target)} releases in {TARGET}.')

    for rel in source:
        tag = rel['tag_name']
        src_assets = assets(SOURCE, rel['id'])
        # A pointer release (made while moving: only latest.json) is never copied.
        if [a['name'] for a in src_assets] == ['latest.json']:
            print(f'{tag}: pointer release, skipped.')
            continue
        dst = target.get(tag)
        if dst is None:
            body = MARKER.sub('', rel.get('body') or '').rstrip()
            body += f"\n\n<!-- wren-published: {rel['published_at'][:10]} -->\n"
            dst = request(TARGET, 'POST', f'{API}/repos/{TARGET}/releases', {
                'tag_name': tag,
                'target_commitish': 'main',
                'name': rel['name'] or f'Wren {tag}',
                'body': body,
                'draft': True,
                'prerelease': False,
            })
            print(f'{tag}: created a draft in {TARGET}.')
        have = {a['name'] for a in assets(TARGET, dst['id'])}
        todo = [a for a in src_assets if a['name'] not in have]
        # latest.json last: its links need the target's asset ids.
        todo.sort(key=lambda a: a['name'] == 'latest.json')
        with tempfile.TemporaryDirectory() as tmp:
            for a in todo:
                path = os.path.join(tmp, 'asset')
                download(SOURCE, a, path)
                with open(path, 'rb') as f:
                    data = f.read()
                if a['name'] == 'latest.json':
                    data = rewrite_latest_json(data.decode(), src_assets, assets(TARGET, dst['id'])).encode()
                upload(dst['id'], a['name'], data, a.get('content_type'))
                print(f"{tag}: copied {a['name']} ({a['size']:,} bytes)")
        if dst['draft']:
            request(TARGET, 'PATCH', f"{API}/repos/{TARGET}/releases/{dst['id']}",
                    {'draft': False, 'make_latest': 'false'})
            print(f'{tag}: published.')
        elif not todo:
            print(f'{tag}: already complete.')

    # The newest published version in the target is the one Wren and the website use.
    published = [r for r in releases(TARGET)
                 if not r['draft'] and not r['prerelease'] and VERSION.match(r['tag_name'] or '')]
    if published:
        newest = max(published, key=key)
        request(TARGET, 'PATCH', f"{API}/repos/{TARGET}/releases/{newest['id']}", {'make_latest': 'true'})
        print(f"Latest release in {TARGET}: {newest['tag_name']}.")


if __name__ == '__main__':
    main()
