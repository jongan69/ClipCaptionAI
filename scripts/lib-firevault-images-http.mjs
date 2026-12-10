import {createHash, timingSafeEqual} from 'node:crypto';
import {constants} from 'node:fs';
import {open, readdir, realpath} from 'node:fs/promises';
import path from 'node:path';

const route = /^\/images(?:\/|\.html$)/;
const collection = /^[a-z0-9][a-z0-9-]{0,79}$/;
const filename = /^[a-z0-9][a-z0-9._-]{0,119}\.(?:jpe?g|png)$/i;
const maxBytes = 25 * 1024 * 1024;
const digest = (value) => createHash('sha256').update(value).digest();

export function createImagesRoute({root, password, uiRoot}) {
  const auth = typeof password === 'string' && password.length >= 24
    ? digest('Basic ' + Buffer.from('firevault:' + password).toString('base64'))
    : null;
  const safeRoot = root && path.resolve(root);
  function reply(res, code, body) {
    res.writeHead(code, {'Content-Type':'application/json; charset=utf-8'});
    res.end(JSON.stringify(body));
  }
  return async function imagesRoute({req,res,url}) {
    if (!route.test(url.pathname)) return false;
    res.setHeader('Cache-Control','private, no-store');
    res.setHeader('Vary','Authorization');
    if (!auth || !safeRoot) { reply(res,404,{error:'Images is disabled.'}); return true; }
    const peer = req.socket.remoteAddress;
    const loopback = ['127.0.0.1', '::1', '::ffff:127.0.0.1'].includes(peer);
    const localName = /^(?:localhost|127\.0\.0\.1|\[::1\])(?::[0-9]+)?$/.test(req.headers.host || '');
    const confidential = req.socket.encrypted || (loopback && (localName || req.headers['x-forwarded-proto'] === 'https'));
    if (!confidential) {reply(res,403,{error:'Images requires local or HTTPS access.'});return true;}
    if (!timingSafeEqual(auth,digest(req.headers.authorization || ''))) {
      res.setHeader('WWW-Authenticate','Basic realm="Private FireVault Images", charset="UTF-8"');
      reply(res,401,{error:'Sign in to view FireVault images.'}); return true;
    }
    if (!['GET','HEAD'].includes(req.method)) { reply(res,405,{error:'Method not allowed.'}); return true; }
    if (['/images/','/images.html','/images/images.js'].includes(url.pathname)) {
      const script=url.pathname.endsWith('.js');
      const handle=await open(path.join(uiRoot,script?'images.js':'images.html'),'r');
      try {
        const data=await handle.readFile();
        res.writeHead(200,{'Content-Type':script?'text/javascript; charset=utf-8':'text/html; charset=utf-8'});
        res.end(req.method==='HEAD'?undefined:data);
      } finally {await handle.close();}
      return true;
    }
    if (url.pathname==='/images/index.json') {
      const rootReal=await realpath(safeRoot).catch(e=>{if(e.code==='ENOENT') return null; throw e;});
      const prefix=(url.searchParams.get('q')||'').trim().toLowerCase().slice(0,120);
      const groups=rootReal?await readdir(rootReal,{withFileTypes:true}):[];
      const names=[];
      for (const dir of groups.filter(x=>x.isDirectory()&&collection.test(x.name)).sort((a,b)=>a.name.localeCompare(b.name))) {
        for (const entry of (await readdir(path.join(rootReal,dir.name),{withFileTypes:true})).sort((a,b)=>a.name.localeCompare(b.name))) {
          if (!entry.isFile() || !filename.test(entry.name) || !`${dir.name} ${entry.name}`.toLowerCase().includes(prefix)) continue;
          names.push({collection:dir.name,name:entry.name,url:`/images/file/${dir.name}/${entry.name}`});
        }
      }
      const start=Number(url.searchParams.get('offset')||0);
      if (!Number.isSafeInteger(start)||start<0) {reply(res,400,{error:'Invalid offset.'});return true;}
      reply(res,200,{items:names.slice(start,start+60),total:names.length,offset:start}); return true;
    }
    const parts=url.pathname.split('/');
    if (parts.length!==5 || parts[2]!=='file' || !collection.test(parts[3]) || !filename.test(parts[4])) {
      reply(res,404,{error:'Image not found.'}); return true;
    }
    let h;
    try {
      const rootReal=await realpath(safeRoot);
      const f=path.join(rootReal,parts[3],parts[4]);
      if (await realpath(f)!==f) throw Object.assign(new Error('Unexpected symlink'),{code:'ENOENT'});
      h=await open(f,constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | constants.O_NONBLOCK);
      const info=await h.stat();
      if (!info.isFile()||info.size<8||info.size>maxBytes) {reply(res,415,{error:'Invalid image.'});return true;}
      const bytes=await h.readFile();
      const png=parts[4].toLowerCase().endsWith('.png');
      const valid=png?bytes.subarray(0,8).equals(Buffer.from('89504e470d0a1a0a','hex')):bytes.subarray(0,3).equals(Buffer.from('ffd8ff','hex'));
      if (!valid || bytes.length>maxBytes) {reply(res,415,{error:'Invalid image.'});return true;}
      const attach=url.searchParams.get('download')==='1';
      res.writeHead(200,{'Content-Type':png?'image/png':'image/jpeg','Content-Length':bytes.length,
        'Content-Disposition':`${attach?'attachment':'inline'}; filename="${parts[4]}"`});
      res.end(req.method==='HEAD'?undefined:bytes);
    } catch (e) {
      if (['ENOENT','ENOTDIR','ELOOP'].includes(e.code)) reply(res,404,{error:'Image not found.'});
      else throw e;
    } finally {await h?.close();}
    return true;
  };
}
