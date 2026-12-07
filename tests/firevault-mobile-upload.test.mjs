import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {runInNewContext} from 'node:vm';
const source = (await readFile(new URL('../assets/firevault/upload.js', import.meta.url), 'utf8'))
  .replace(/import .*\n/, '')
  .replace('export function', 'function');
function setup(size = 100) {
  const nodes = Object.fromEntries(
    ['upload', 'uploadProgress', 'uploadStatus'].map((id) => [
      id,
      {hidden: true, files: [{size, name: 'clip.mp4'}]},
    ]),
  );
  const messages = [],
    requests = [];
  let refreshes = 0;
  class XHR {
    upload = {};
    headers = {};
    open(method, url) {
      this.method = method;
      this.url = url;
    }
    setRequestHeader(key, value) {
      this.headers[key] = value;
    }
    send(file) {
      this.file = file;
      requests.push(this);
    }
  }
  const context = {
    document: {getElementById: (id) => nodes[id]},
    XMLHttpRequest: XHR,
    toast: (text) => messages.push(text),
  };
  runInNewContext(source, context);
  context.bindUpload({
    token: () => 'test-token',
    refresh: () => refreshes++,
    meter: (node, value) => {
      node.value = value;
    },
  });
  nodes.upload.onchange();
  return {nodes, messages, requests, refreshes: () => refreshes};
}
test('upload shows pending immediately, waits for validation, and refreshes only accepted media', () => {
  const state = setup(),
    request = state.requests[0];
  assert.equal(request.headers['X-FireVault-Token'], 'test-token');
  assert.equal(state.nodes.upload.disabled, true);
  assert.match(state.messages[0], /started/);
  request.upload.onprogress({lengthComputable: true, loaded: 100, total: 100});
  assert.match(state.nodes.uploadStatus.textContent, /validating/);
  assert.equal(state.refreshes(), 0);
  request.status = 201;
  request.responseText = '{"ok":true}';
  request.onload();
  assert.equal(state.refreshes(), 1);
  assert.match(state.messages.at(-1), /complete/);
  request.onloadend();
  assert.equal(state.nodes.upload.disabled, false);
  assert.equal(state.nodes.uploadProgress.hidden, true);
});
test('server rejection, invalid response and network failure never report upload success', () => {
  for (const responseText of ['{"error":"Disk full"}', 'not json']) {
    const state = setup(),
      request = state.requests[0];
    request.status = 400;
    request.responseText = responseText;
    request.onload();
    assert.equal(state.refreshes(), 0);
    assert.equal(
      state.messages.some((text) => text.includes('complete')),
      false,
    );
  }
  const state = setup();
  state.requests[0].onerror();
  assert.match(state.messages.at(-1), /interrupted/);
  assert.equal(state.refreshes(), 0);
  assert.equal(setup(26e9).requests.length, 0);
});
