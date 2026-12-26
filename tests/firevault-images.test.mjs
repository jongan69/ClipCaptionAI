import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdir,mkdtemp,writeFile,rm,symlink} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';

test('FireVault Images has a private, searchable read-only gallery and safe original downloads',async()=>{
 const fixture=await mkdtemp(path.join(os.tmpdir(),'firevault-images-test-'));
 const source=path.join(fixture,'images');
 const group=path.join(source,'example-episode');
 const id='private-thumbnails-fixture-token-1234';
 const auth='Basic '+Buffer.from('firevault:'+id).toString('base64');
 const jpeg=Buffer.from([255,216,255,224,1,2,3,4,255,217]);
 await mkdir(group,{recursive:true});
 await writeFile(path.join(group,'episode-00001-reaction.jpg'),jpeg);
 await writeFile(path.join(group,'pretend.jpg'),Buffer.alloc(20));
 await writeFile(path.join(group,'original.mov'),'private video');
 await writeFile(path.join(fixture,'outside.jpg'),jpeg);
 try {await symlink(path.join(fixture,'outside.jpg'),path.join(group,'point-to-outside.jpg'));} catch(e){if(e.code!=='EPERM')throw e;}
 const hosts=new Set();
 const uiRoot=fileURLToPath(new URL('../assets/firevault',import.meta.url));
 const server=createFireVaultServer({hosts,imagesRoot:source,imagesPassword:id,uiRoot});
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
 const base='http://127.0.0.1:'+server.address().port;
 hosts.add(new URL(base).host);
 try {
  const get=(url,init={})=>fetch(base+url,{...init,headers:{authorization:auth,...init.headers}});
  assert.equal((await fetch(base+'/images/')).status,401);
  assert.equal((await fetch(base+'/images/index.json')).status,401);
  assert.equal((await fetch(base+'/images/file/example-episode/episode-00001-reaction.jpg')).status,401);
  assert.match(await (await get('/images/')).text(),/Search image or collection/);
  const list=await get('/images/index.json?q=reaction');assert.equal(list.headers.get('cache-control'),'private, no-store');
  const result=await list.json();assert.equal(result.total,1);
  assert.equal((await (await get('/images/index.json?q=original.mov')).json()).total,0);
  assert.equal((await (await get('/images/index.json?q=point-to-outside')).json()).total,0);
  assert.equal((await get('/images/file/example-episode/point-to-outside.jpg')).status,404);
  assert.equal((await get('/images/file/example-episode/pretend.jpg')).status,415);
  assert.equal((await get('/images/file/example-episode/original.mov')).status,404);
  assert.equal((await get(result.items[0].url,{method:'POST'})).status,405);
  const download=await get(result.items[0].url+'?download=1');
  assert.equal(download.headers.get('content-type'),'image/jpeg');
  assert.match(download.headers.get('content-disposition'),/^attachment/);
  assert.deepEqual(Buffer.from(await download.arrayBuffer()),jpeg);
  const head=await get(result.items[0].url,{method:'HEAD'});assert.equal(head.status,200); assert.equal((await head.arrayBuffer()).byteLength,0);
 }finally{await new Promise(resolve=>server.close(resolve));await rm(fixture,{recursive:true,force:true});}
});
