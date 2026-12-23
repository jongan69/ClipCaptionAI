import {describe, it} from 'node:test';
import assert from 'node:assert';
import {
  PROVIDERS,
  resolveProvider,
  resolveModel,
  createClient,
  chatCompletion,
  structuredChatCompletion,
} from '../scripts/ai-provider.mjs';

process.env.CCA_DISABLE_OLLAMA = '1';

// Restore process.env after a mutating test, even on failure.
const withEnv = (mutator, fn) => {
  const prev = {...process.env};
  const restore = () => {
    process.env = prev;
  };
  try {
    mutator();
    const result = fn();
    if (result && typeof result.finally === 'function') return result.finally(restore);
    restore();
    return result;
  } catch (error) {
    restore();
    throw error;
  }
};

// Fake OpenAI-compatible client for exercising the request-shaping path.
const mockClient = (handler) => ({
  chat: {completions: {create: handler}},
});

const jsonResponse = (content) => ({
  choices: [{message: {content}}],
});

// ── Provider registry ─────────────────────────────────────────────────

describe('local-only provider contract',()=>{
  it('does not enable paid providers even when legacy credentials exist',()=>withEnv(()=>{
    process.env.CCA_DISABLE_OLLAMA='1';
    process.env.OPENAI_API_KEY='test-only';
    process.env.DEEPSEEK_API_KEY='test-only';
  },()=>{
    assert.deepEqual(Object.keys(PROVIDERS),['ollama']);
    assert.equal(resolveProvider().provider,null);
    assert.throws(()=>resolveProvider({provider:'openai'}),/disabled/);
    assert.throws(()=>resolveProvider({provider:'deepseek'}),/disabled/);
  }));
  it('resolves local only and pins model regardless of legacy caller override',()=>{
    const resolved=resolveProvider({provider:'ollama'});
    assert.equal(resolveModel({resolved,model:'gpt-4.1-mini'}),'qwen3:4b');
  });
  it('rejects missing model and never fetches remote transport',async()=>{
    const urls=[];
    const client=createClient(resolveProvider({provider:'ollama'}),{fetchImpl:async(url,init)=>{
      urls.push(url);assert.equal(init.redirect,'error');
      return {ok:true,json:async()=>({models:[]})};
    }});
    await assert.rejects(client.chat.completions.create({model:'qwen3:4b'}),/not installed/);
    await assert.rejects(client.chat.completions.create({model:'gpt-4.1-mini'}),/permitted/);
    assert.deepEqual(urls,['http://127.0.0.1:11434/api/tags']);
  });
  it('only sends the installed pinned local model to the fixed loopback endpoint',async()=>{
    const urls=[];
    const client=createClient(resolveProvider({provider:'ollama'}),{fetchImpl:async(url,init)=>{
      urls.push(url);assert.equal(init.redirect,'error');
      if(url.endsWith('/api/tags'))return {ok:true,json:async()=>({models:[{name:'qwen3:4b',size:123,digest:'local-test'}]})};
      assert.equal(JSON.parse(init.body).model,'qwen3:4b');
      assert.equal(init.headers.Authorization,undefined);
      return {ok:true,json:async()=>jsonResponse('local')};
    }});
    const result=await client.chat.completions.create({model:'qwen3:4b',messages:[]});
    assert.equal(result.choices[0].message.content,'local');
    assert.deepEqual(urls,['http://127.0.0.1:11434/api/tags','http://127.0.0.1:11434/v1/chat/completions']);
  });
});

describe('chatCompletion', () => {
  it('sends system/user messages and the resolved model', async () => {
    let captured;
    const client = mockClient(async (params) => {
      captured = params;
      return jsonResponse('hello');
    });

    const text = await chatCompletion(client, {
      model: 'test-model',
      systemPrompt: 'sys',
      userPrompt: 'user',
    });
    assert.strictEqual(text, 'hello');
    assert.strictEqual(captured.model, 'test-model');
    assert.deepStrictEqual(captured.messages, [
      {role: 'system', content: 'sys'},
      {role: 'user', content: 'user'},
    ]);
    assert.strictEqual(captured.response_format, undefined);
  });

  it('adds response_format json_object in jsonMode', async () => {
    let captured;
    const client = mockClient(async (params) => {
      captured = params;
      return jsonResponse('{}');
    });

    await chatCompletion(client, {model: 'm', systemPrompt: 's', userPrompt: 'u', jsonMode: true});
    assert.deepStrictEqual(captured.response_format, {type: 'json_object'});
  });

  it('strips markdown fences from the response', async () => {
    const client = mockClient(async () => jsonResponse('```json\n{"a":1}\n```'));
    const text = await chatCompletion(client, {model: 'm', systemPrompt: 's', userPrompt: 'u'});
    assert.strictEqual(text, '{"a":1}');
  });

  it('returns empty string when the response has no content', async () => {
    const client = mockClient(async () => ({choices: []}));
    const text = await chatCompletion(client, {model: 'm', systemPrompt: 's', userPrompt: 'u'});
    assert.strictEqual(text, '');
  });
});

// ── structuredChatCompletion (JSON parse + retry) ─────────────────────

describe('structuredChatCompletion', () => {
  it('parses valid JSON on the first attempt', async () => {
    let calls = 0;
    const client = mockClient(async () => {
      calls += 1;
      return jsonResponse('{"clips": [{"title": "a"}]}');
    });

    const parsed = await structuredChatCompletion(client, {
      model: 'm',
      systemPrompt: 's',
      userPrompt: 'u',
    });
    assert.deepStrictEqual(parsed, {clips: [{title: 'a'}]});
    assert.strictEqual(calls, 1);
  });

  it('retries once with a repair prompt when JSON is invalid', async () => {
    const prompts = [];
    const client = mockClient(async (params) => {
      prompts.push(params.messages[1].content);
      return jsonResponse(prompts.length === 1 ? 'not json at all' : '{"ok": true}');
    });

    const parsed = await structuredChatCompletion(client, {
      model: 'm',
      systemPrompt: 's',
      userPrompt: 'original prompt',
    });
    assert.deepStrictEqual(parsed, {ok: true});
    assert.strictEqual(prompts.length, 2);
    assert.match(prompts[1], /raw JSON only/);
    assert.match(prompts[1], /original prompt/);
  });

  it('throws a descriptive error when JSON stays invalid after retry', async () => {
    let calls = 0;
    const client = mockClient(async () => {
      calls += 1;
      return jsonResponse('still not json');
    });

    await assert.rejects(
      structuredChatCompletion(client, {model: 'm', systemPrompt: 's', userPrompt: 'u'}),
      /Model returned invalid JSON after retry/,
    );
    assert.strictEqual(calls, 2);
  });

  it('does not retry network/API errors', async () => {
    let calls = 0;
    const client = mockClient(async () => {
      calls += 1;
      const error = new Error('connect ECONNREFUSED');
      error.status = 500;
      throw error;
    });

    await assert.rejects(
      structuredChatCompletion(client, {model: 'm', systemPrompt: 's', userPrompt: 'u'}),
      /ECONNREFUSED/,
    );
    assert.strictEqual(calls, 1);
  });
});
