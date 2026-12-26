const form=document.querySelector('#filters'), search=document.querySelector('#q'), status=document.querySelector('#status'), grid=document.querySelector('#images'), more=document.querySelector('#more');
let offset=0, sequence=0;
async function load(reset=false) {
  if(reset){offset=0;grid.replaceChildren();}
  const seq=++sequence;
  more.hidden=true;
  status.textContent='Loading images…';
  try {
    const r=await fetch('/images/index.json?'+new URLSearchParams({q:search.value,offset}));
    if(!r.ok) throw new Error();
    const data=await r.json();
    if(seq!==sequence)return;
    for(const item of data.items) {
      const card=document.createElement('article'), img=document.createElement('img'), title=document.createElement('h2'), download=document.createElement('a');
      img.src=item.url;img.alt=item.name;img.loading='lazy';img.width=320;
      title.textContent=item.name;download.href=item.url+'?download=1';download.textContent='Download original';
      const group=document.createElement('p');group.textContent=item.collection;
      card.append(img,title,group,download);grid.append(card);
    }
    offset+=data.items.length;
    status.textContent=data.total ? offset+' of '+data.total+' images' : 'No images found.';
    more.hidden=offset>=data.total;
  }catch {if(seq===sequence)status.textContent='Images could not be loaded. Try reloading or check access.';}
}
form.addEventListener('submit',e=>{e.preventDefault();load(true);});
more.addEventListener('click',()=>load());
load();
