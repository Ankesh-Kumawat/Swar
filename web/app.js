'use strict';
const $=id=>document.getElementById(id);
const all=selector=>[...document.querySelectorAll(selector)];
const hud=document.documentElement.dataset.view==='hud';
const paths={
  wave:"M3 10v4M7.5 6v12M12 3v18M16.5 7v10M21 10v4",
  history:"M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l3 2",
  download:"M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2",
  book:"M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14",
  globe:"M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0M2.5 12h19M12 2.5q-9 9.5 0 19 9-9.5 0-19",
  settings:"M10 2h4l.6 2.3 2.3 1.3 2.3-.7 2 3.5-1.7 1.8v3.6l1.7 1.8-2 3.5-2.3-.7-2.3 1.3L14 22h-4l-.6-2.3-2.3-1.3-2.3.7-2-3.5 1.7-1.8v-3.6L2.8 8.4l2-3.5 2.3.7 2.3-1.3L10 2ZM15.4 12a3.4 3.4 0 1 1-6.8 0 3.4 3.4 0 1 1 6.8 0",
  shield:"M12 2l8 3v6q0 7-8 11-8-4-8-11V5zM8.5 12l2.4 2.4 4.7-5",
  down:"M6 9l6 6 6-6",minus:"M5 12h14",max:"M5 5h14v14H5z",x:"M5 5l14 14M19 5 5 19",
  mic:"M9 6a3 3 0 1 1 6 0v5a3 3 0 1 1-6 0zM5 10v1a7 7 0 0 0 14 0v-1M12 18v3",
  stop:"M7 5h10q2 0 2 2v10q0 2-2 2H7q-2 0-2-2V7q0-2 2-2Z",
  trash:"M3 6h18M9 6V3h6v3M5 6l1 14q0 1 1.5 1h9q1.5 0 1.5-1l1-14M10 10v7M14 10v7",
  copy:"M9 8h10q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2v-9q0-2 2-2M4 16q-1 0-1-2V5q0-2 2-2h9q2 0 2 2",
  plus:"M12 4v16M4 12h16",search:"M17.5 10.5a7 7 0 1 1-14 0 7 7 0 1 1 14 0M16 16l5 5",
  star:"M12 2l3 6.4 7 .8-5.2 4.9 1.4 7L12 18l-6.2 3.1 1.4-7L2 9.2l7-.8Z",
  refresh:"M20 10a8 8 0 1 0-1 6M20 4v6h-6",
  check:"M5 12l4 4L19 6",
  power:"M12 2v10M6 5a9 9 0 1 0 12 0",
};
function icon(name) {
  return '<svg viewBox="0 0 24 24" fill="'+(name==='stop'?'currentColor':'none')+'" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="'+paths[name]+'"/></svg>';
}
all('[data-i]').forEach(i=>i.innerHTML=icon(i.dataset.i));
const send=(action,params={})=>window.ipc?.postMessage(JSON.stringify({action,...params}));
const art=hud?null:makeArt();
let cfg,langs=[],historyItems=[],devices=[],modelPacks=[],modelsDir='',modelFilter='all',modelProgress={},page='dictate',tab='words',capturing=null,filter=false;
let phase='idle',previous='',startTime,timer,toastTimer,frameCount=0;
let locked=false, globalError='';
const transcript=$('transcript');
const meter=$(hud?'mini-meter':'meter');
const clock=$(hud?'mini-time':'time');
const shortcut=key=>key?[key.mods&2?'Ctrl':'',key.mods&1?'Alt':'',key.mods&4?'Shift':'',key.vk===32?'Space':key.vk>=112?'F'+(key.vk-111):String.fromCharCode(key.vk)].filter(Boolean).map(k=>'<kbd>'+k+'</kbd>').join(''):'Disabled';
const codeOf=code=>code.split(/[-_]/)[0].toUpperCase();
const elapsed=ms=>String(Math.floor(ms/60000)).padStart(2,'0')+':'+String(Math.floor(ms/1000)%60).padStart(2,'0');
const langName=code=>code==='auto'?'Auto · Favorites':code==='all'?'Auto · All languages':langs.find(l=>l.code===code)?.name||code;
const busy=()=>phase!=='idle';
function node(tag,cls='',text=''){
  const e=document.createElement(tag);e.className=cls;e.textContent=text;return e;
}
function button(label,fn,shape,cls=''){
  const e=node('button',cls);e.title=label;e.ariaLabel=label;
  if(shape)e.innerHTML='<i>'+icon(shape)+'</i>';else e.textContent=label;
  e.onclick=fn;return e;
}
function toast(text){
  $('toast').textContent=text;$('toast').classList.add('visible');
  clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('toast').classList.remove('visible'),3600);
}
function confirmAction(title,detail,label,fn){
  const d=$('confirm');d.querySelector('h3').textContent=title;d.querySelector('p').textContent=detail;
  $('yes').textContent=label;$('yes').onclick=()=>{d.close();fn()};
  $('no').onclick=()=>d.close();d.showModal();
}
function save(delta){
  if(busy()){toast('Finish dictating first');return}
  send('save',{settings:{...cfg,...delta}});
}
function animate(){
  art?.update(phase==='listening',cfg?.reduce_motion,document.hidden||page!=='dictate'||locked);
}
function go(next){
  if(busy()&&next!=='dictate'){toast('Finish dictating first');return}
  if(capturing)send('resume');
  page=next;$('chooser').hidden=true;
  all('[data-page]').forEach(b=>{b.classList.toggle('active',b.dataset.page===page);if(b.dataset.page===page)$('title').textContent=b.textContent});
  all('section').forEach(s=>s.classList.toggle('current',s.id===page));
  if(next==='languages')renderLanguages();
  if(next==='models'){send('models_list');renderModels();}
  if(next==='settings')send('devices');
  if(next==='history')renderHistory();
  if(next==='words')renderWords();
  animate();
}
function updateText(){
  const s=transcript.value.trim(),n=s?s.split(/\s+/).length:0;
  $('count').textContent=n+' word'+(n===1?'':'s');
  $('copy').disabled=$('erase').disabled=busy()||!s;
}
function idleHint(){
  const hint=$('hint');
  if(globalError){
    hint.replaceChildren(button('Shortcut unavailable · Open settings',()=>go('settings')));
  }else if(cfg?.talk){
    hint.innerHTML=(cfg.hold?'Hold ':'Press ')+shortcut(cfg.talk)+(cfg.insert?' in any app':' to dictate into Swar');
  }else hint.textContent='Use the button to dictate here';
}
function reset(){
  phase='idle';clearInterval(timer);meter.replaceChildren();clock.textContent='';
  document.body.classList.remove('recording');
  if(!hud){
    $('record').disabled=false;
    $('record').querySelector('span').textContent='Start dictation';
    $('record').querySelector('i').innerHTML=icon('mic');
    transcript.readOnly=false;idleHint();updateText();animate();
  }else{
    $('esc').hidden=true;
  }
}
function paintMeter(value){
  art?.level(value);
  frameCount+=.69;
  [...meter.children].forEach((b,i)=>{
    const sample=.42+.58*Math.sin(frameCount-i*.71)**2;
    b.style.transform='scaleY('+(0.15+Math.min(1,value*2)*sample*0.85)+')';
  });
}
function hudNotice(text){
  $('live-status').textContent=text;
  $('live').textContent='';$('capsule').classList.remove('full');$('esc').hidden=true;
}
function showLiveText(text){
  const live=$('live');
  if(!text||live.textContent===text)return;
  live.textContent=text;
  live.scrollTop=live.scrollHeight;
}
function reportHudBounds(){
  const pill=$('capsule'), box=pill.getBoundingClientRect();
  if(!innerWidth||!innerHeight||!box.width||!box.height)return;
  const radius=parseFloat(getComputedStyle(pill).borderTopLeftRadius);
  send('hudBounds',{full:pill.classList.contains('full'),bounds:[
    box.left/innerWidth,box.top/innerHeight,box.right/innerWidth,box.bottom/innerHeight,radius/innerWidth
  ]});
}
function liveEvent(e){
  switch(e.type){
    case 'start':
      if(phase==='listening')break;
      phase='listening';startTime=Date.now();clock.textContent='00:00';
      clearInterval(timer);timer=setInterval(()=>clock.textContent=elapsed(Date.now()-startTime),300);
      document.body.classList.add('recording');
      meter.replaceChildren(...Array.from({length:hud?22:16},()=>node('b')));
      if(hud){
        $('capsule').classList.add('full');$('esc').hidden=!e.escape;
        $('live-status').textContent='Listening';$('live').textContent='';
        $('live').dataset.placeholder='Waiting for speech…';
        document.body.classList.toggle('reduced',e.reduced);
      }else{
        previous=transcript.value;transcript.value='';transcript.readOnly=true;
        $('caption').textContent='Listening';
        $('record').querySelector('span').textContent='Stop dictation';
        $('record').querySelector('i').innerHTML=icon('stop');
        $('hint').innerHTML=e.escape?'Press <kbd>Esc</kbd> to cancel':'Listening on this device';
        go('dictate');updateText();
      }
      break;
    case 'level': if(phase==='listening')paintMeter(e.value);break;
    case 'preview':
      if(hud){
        const status='Listening · '+codeOf(e.language);
        if(phase==='listening'&&$('live-status').textContent!==status)$('live-status').textContent=status;
        // A language recheck can briefly produce a blank partial. Keep the last
        // draft until its replacement arrives, without clearing the live region.
        showLiveText(e.text);
      }else{
        if(e.text && transcript.value!==e.text){
          transcript.value=e.text;transcript.scrollTop=transcript.scrollHeight;
        }
        if(phase==='listening')$('caption').textContent='Live · '+langName(e.language);
        updateText();
      }break;
    case 'processing':
      phase='processing';clearInterval(timer);paintMeter(0);
      if(hud){
        $('live-status').textContent='Finishing…';
        $('live').dataset.placeholder='Transcribing audio…';
      }
      else {$('caption').textContent='Finishing…';$('record').disabled=true;$('record').querySelector('span').textContent='Finishing…';animate()}
      break;
    case 'cancel':
      reset();if(hud)hudNotice(e.text);
      else{transcript.value=previous;$('caption').textContent='Transcript';updateText();toast(e.text)}
      break;
    case 'done':
      reset();previous='';
      if(hud){
        $('live-status').textContent=e.typing?'Typing…':'Ready in Swar';
        showLiveText(e.entry.text);
      }
      else{
        transcript.value=e.entry.text;transcript.scrollTop=0;updateText();
        $('caption').textContent=langName(e.entry.language);
        clock.textContent=elapsed(e.entry.duration);
      }
      break;
    case 'delivery':
      if(hud)$('live-status').textContent=e.text;else toast(e.text);break;
    case 'cycle':
      if(hud)hudNotice(e.text);else toast(e.text);break;
  }
}
function renderDevices(){
  $('device').replaceChildren(new Option('Windows default',''),...devices.map(([_,name])=>new Option(name,name)));
  if(cfg.mic&&!devices.some(d=>d[1]===cfg.mic))$('device').add(new Option(cfg.mic+' · offline',cfg.mic));
  $('device').value=cfg.mic;$('mic').querySelector('span').textContent=cfg.mic||'Default microphone';
}
function applySettings(s,error){
  cfg=s;capturing=null;globalError=error||'';
  document.body.classList.toggle('reduced',cfg.reduce_motion);
  const label=cfg.language==='auto'?'Auto · '+cfg.favorites.slice(0,3).map(codeOf).join(' / ')+(cfg.favorites.length>3?' +'+(cfg.favorites.length-3):''):langName(cfg.language);
  $('language').querySelector('span').textContent=label;
  all('[data-key]').forEach(b=>{b.innerHTML=shortcut(cfg[b.dataset.key]);b.classList.remove('capturing')});
  all('[data-off]').forEach(b=>b.disabled=!cfg[b.dataset.off]);
  all('[data-hold]').forEach(b=>b.classList.toggle('selected',String(cfg.hold)===b.dataset.hold));
  $('mode-help').textContent=cfg.hold?'Mic stays on for 0.5s after release':'Press once to start and again to stop';
  $('key-error').textContent=globalError;
  all('[data-setting]').forEach(box=>box.checked=cfg[box.dataset.setting]);
  $('style').value=cfg.style;
  $('style-help').textContent={natural:'Keep model punctuation and paragraphs',clean:'Remove common English fillers like “um”',plain:'Lowercase and drop the final period'}[cfg.style];
  renderDevices();renderChooser();if(!busy())idleHint();
  if(page==='languages')renderLanguages();
  if(page==='words')renderWords();
  if(page==='history')renderHistory();
  animate();
}
function choose(code){
  $('chooser').hidden=true;save({language:code});
}
function renderChooser(){
  const codes=[...new Set(['auto','all',...cfg.favorites,cfg.language])];
  $('chooser').replaceChildren(...codes.map(code=>{
    const b=button(langName(code),()=>choose(code),null,code===cfg.language?'selected':'');
    if(code===cfg.language)b.append(node('div','spacer'),checkmark());return b;
  }),button('All languages & scripts',()=>go('languages')));
}
function checkmark(){const el=node('i');el.innerHTML=icon('check');return el}
function empty(shape,title,detail){
  const div=node('div','empty');div.innerHTML='<i>'+icon(shape)+'</i>';
  div.append(node('h3','',title),node('p','',detail));return div;
}
function renderModels(){
  const grid=$('model-grid');if(!grid)return;
  const q=($('find-model')?.value||'').toLowerCase().trim();
  const dirEl=$('models-dir');
  if(dirEl)dirEl.textContent=modelsDir?`Folder: ${modelsDir}`:'';
  const items=modelPacks.filter(m=>{
    if(modelFilter==='core'&&m.category!=='Core')return false;
    if(modelFilter==='installed'&&!m.installed)return false;
    if(modelFilter==='missing'&&m.installed)return false;
    return !q||m.name.toLowerCase().includes(q)||m.file.toLowerCase().includes(q);
  });
  if(!items.length){
    grid.replaceChildren(empty('search','No matching models','Try another filter or search term.'));
    return;
  }
  grid.replaceChildren(...items.map(m=>{
    const prog=modelProgress[m.file];
    const card=node('div','mcard glass'+(m.installed?' installed':''));
    const head=node('div','mhead');
    const title=node('div','mtitle',m.name);title.title=m.name;
    head.append(title);
    const badge=node('span','mbadge '+(m.installed?'ok':m.category==='Core'?'core':'miss'),m.installed?'Installed':m.category);
    head.append(badge);
    card.append(head);
    if(prog&&!prog.done){
      const pct=prog.total?Math.min(99,Math.round((prog.downloaded/prog.total)*100)):0;
      const barWrap=node('div','mprog');
      const bar=node('div','mbar');bar.style.width=pct+'%';
      barWrap.append(bar);
      const ptxt=node('div','mmeta');
      ptxt.append(node('span','',`${(prog.downloaded/1048576).toFixed(1)}/${(prog.total/1048576).toFixed(1)} MB`),node('span','',`${pct}%`));
      card.append(barWrap,ptxt);
    }else if(prog?.error){
      card.append(node('div','merr',prog.error));
    }
    const foot=node('div','mfoot');
    const st=node('span','mmeta',`${m.file.replace(/\.(tzf|onnx|bin|tpar)\.gz$/,'')} · ${m.sizeMb.toFixed(1)} MB`);
    st.title=m.file;
    const act=node('button',m.installed?'rm':'primary-pill',prog&&!prog.done?'…':m.installed?'Remove':'Download');
    act.disabled=Boolean(prog&&!prog.done);
    act.onclick=()=>{
      if(m.installed){
        send('delete_model',{file:m.file});
      }else{
        modelProgress[m.file]={downloaded:0,total:Math.round(m.sizeMb*1048576),done:false,error:null};
        renderModels();
        send('download_model',{file:m.file});
      }
    };
    foot.append(st,act);
    card.append(foot);
    return card;
  }));
}
function renderLanguages(){
  const query=$('find-language').value.toLowerCase().trim(),grid=$('lang-grid');
  $('lang-help').textContent=langs.length+' modes · Auto picks one language per recording. Star at least two favorites. Auto uses the first starred script for each language.';
  const opts=[{code:'auto',name:'Auto · Favorites'},{code:'all',name:'Auto · All languages'},...langs.slice().sort((a,b)=>a.name.localeCompare(b.name))];
  grid.replaceChildren();
  for(const {code,name} of opts){
    const auto=['auto','all'].includes(code),saved=cfg.favorites.includes(code);
    if((filter&&!saved&&!auto)||!(name+' '+code).toLowerCase().includes(query))continue;
    const el=node('div','lang'+(cfg.language===code?' selected':''));
    const b=button(name,()=>choose(code),null,'pick');
    b.prepend(node('span','tag',auto?'A':codeOf(code)));
    el.append(b);
    if(!auto) el.append(button((saved?'Unstar ':'Star ')+name,()=>{
      if(saved&&cfg.favorites.length===2){toast('Keep at least two favorites. Add a new one first.');return}
      save({favorites:saved?cfg.favorites.filter(c=>c!==code):[...cfg.favorites,code]});
    },'star','star'+(saved?' saved':'')));
    else if(cfg.language===code)el.append(checkmark());
    grid.append(el);
  }
  if(!grid.children.length)grid.append(empty('search','No matches','Try a different name or language code.'));
}
function renderHistory(){
  const query=$('find-history').value.toLowerCase().trim();
  $('privacy').textContent=cfg.history?'Saved locally · Up to 100 recent transcripts':'Session only · History disappears when you quit Swar';
  $('clear').disabled=!historyItems.length;
  const entries=$('entries');entries.replaceChildren();
  for(const entry of historyItems){
    if(!entry.text.toLowerCase().includes(query))continue;
    const div=node('div','item'),row=node('div','row');
    const when=new Date(entry.at).toLocaleString(undefined,{dateStyle:'medium',timeStyle:'short'});
    row.append(node('small','',when+'  ·  '+langName(entry.language)+'  ·  '+elapsed(entry.duration)),node('div','spacer'),
      button('Copy transcript',()=>send('copy',{text:entry.text}),'copy'),button('Delete transcript',()=>send('remove',{at:entry.at}),'trash'));
    const text=node('p','',entry.text);text.dir='auto';div.append(row,text);entries.append(div);
  }
  if(!entries.children.length)entries.append(query?empty('search','No matches','Try another word.'):empty('history','No dictations yet','Your finished transcripts will appear here.'));
}
function renderWords(){
  const rules=tab==='rules';
  all('[data-tab]').forEach(b=>b.classList.toggle('selected',b.dataset.tab===tab));
  $('written').hidden=!rules;$('written').required=rules;
  $('spoken').placeholder=rules?'Spoken phrase, e.g. my sign off':'Add a name or a technical term';
  $('word-help').textContent=rules?'Replace a spoken phrase with your own text after dictation.':'Give the recognizer a hint about names, projects and unusual words. Add up to 64.';
  const list=$('word-list');list.replaceChildren();
  cfg[tab].forEach((entry,i)=>{
    const div=node('div','item'),row=node('div','row');
    row.append(node('b','',rules?entry.spoken:entry),node('div','spacer'),button('Remove',()=>save({[tab]:cfg[tab].filter((_,j)=>i!==j)}),'trash'));
    div.append(row);
    if(rules)div.append(node('p','',entry.written));list.append(div);
  });
  if(!list.children.length)list.append(empty('book',rules?'No snippets yet':'No personal words yet',rules?'Try a phrase you say often.':'Add a word above to use it in future dictations.'));
}
function bindControls(){
  all('[data-page]').forEach(b=>b.onclick=()=>go(b.dataset.page));
  all('[data-cmd]').forEach(b=>b.onclick=()=>send(b.dataset.cmd));
  all('.drag').forEach(el=>el.addEventListener('mousedown',e=>{
    if(e.button===0&&!e.target.closest('button'))send(e.detail===2?'maximize':'drag');
  }));
  $('record').onclick=()=>send('toggle');
  $('mic').onclick=()=>go('settings');
  $('copy').onclick=()=>send('copy',{text:transcript.value});
  $('erase').onclick=()=>{transcript.value='';clock.textContent='';$('caption').textContent='Transcript';updateText()};
  transcript.oninput=updateText;
  $('language').onclick=()=>{if(!busy())$('chooser').hidden=!$('chooser').hidden};
  document.addEventListener('mousedown',e=>{
    if(!e.target.closest('#chooser,#language'))$('chooser').hidden=true;
    if(capturing&&!e.target.closest('[data-key]'))send('resume');
  });
  $('find-language').oninput=renderLanguages;
  $('find-history').oninput=renderHistory;
  if($('find-model'))$('find-model').oninput=renderModels;
  all('[data-mfilter]').forEach(b=>b.onclick=()=>{
    modelFilter=b.dataset.mfilter;
    all('[data-mfilter]').forEach(x=>x.classList.toggle('selected',x===b));
    renderModels();
  });
  if($('install-starter'))$('install-starter').onclick=()=>{
    const starter=['silero_vad.onnx.gz','tinylid.bin.gz','tinypar.tpar.gz','en-es-it-pt.tzf.gz','hi-mr-ur.tzf.gz'];
    let queued=0;
    starter.forEach(file=>{
      const m=modelPacks.find(p=>p.file===file);
      if(m&&!m.installed&&!(modelProgress[file]&&!modelProgress[file].done)){
        modelProgress[file]={downloaded:0,total:Math.round(m.sizeMb*1048576),done:false,error:null};
        send('download_model',{file});
        queued++;
      }
    });
    if(queued){renderModels();toast(`Downloading ${queued} starter model(s)…`);}
    else toast('Starter models already installed!');
  };
  $('favorite-filter').onclick=()=>{filter=!filter;$('favorite-filter').classList.toggle('selected',filter);renderLanguages()};
  $('clear').onclick=()=>confirmAction('Clear history?','Remove all transcripts from history. The current editor will stay open.','Clear all',()=>send('clear'));
  all('[data-tab]').forEach(b=>b.onclick=()=>{tab=b.dataset.tab;$('word-form').reset();renderWords()});
  $('word-form').onsubmit=e=>{
    e.preventDefault();
    const spoken=$('spoken').value.trim(),written=$('written').value.trim();
    if(!spoken||(tab==='rules'&&!written))return;
    if(cfg[tab].some(o=>(o.spoken||o).toLowerCase()===spoken.toLowerCase())){toast('Already in your dictionary');return}
    save({[tab]:[...cfg[tab],tab==='words'?spoken:{spoken,written}]});
    $('word-form').reset();$('spoken').focus();
  };
  all('[data-key]').forEach(b=>b.onclick=()=>{
    all('[data-key]').forEach(k=>{k.classList.remove('capturing');k.innerHTML=shortcut(cfg[k.dataset.key])});
    capturing=b.dataset.key;b.classList.add('capturing');b.textContent='Press keys…';send('rebind');
  });
  all('[data-off]').forEach(b=>b.onclick=()=>save({[b.dataset.off]:null}));
  document.addEventListener('keydown',e=>{
    if(!capturing){
      if(e.key==='Escape'){$('chooser').hidden=true;if(busy())send('cancel')}
      return;
    }
    e.preventDefault();e.stopPropagation();
    if(e.repeat||['Control','Shift','Alt','Meta'].includes(e.key))return;
    if(e.key==='Escape'){send('resume');return}
    if(e.metaKey){toast('Use Ctrl, Alt or Shift instead of the Windows key');return}
    const mods=Number(e.altKey)+2*Number(e.ctrlKey)+4*Number(e.shiftKey);
    save({[capturing]:{mods,vk:e.keyCode}});
  },true);
  all('[data-hold]').forEach(b=>b.onclick=()=>save({hold:b.dataset.hold==='true'}));
  all('select').forEach(sel=>{
    if(sel.dataset.enhanced)return;
    sel.dataset.enhanced='1';
    sel.hidden=true;
    const wrap=document.createElement('div');
    wrap.className='cselect';
    const btn=document.createElement('button');
    btn.type='button';
    btn.className='cselect-btn';
    const menu=document.createElement('div');
    menu.className='cselect-menu';
    menu.hidden=true;
    const sync=()=>{
      const opt=sel.options[sel.selectedIndex]||sel.options[0];
      btn.innerHTML=`<span>${opt?opt.textContent:''}</span><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>`;
      menu.innerHTML='';
      [...sel.options].forEach((o,idx)=>{
        const item=document.createElement('button');
        item.type='button';
        item.className='cselect-opt'+(idx===sel.selectedIndex?' selected':'');
        item.textContent=o.textContent;
        item.onclick=()=>{
          sel.selectedIndex=idx;
          sel.dispatchEvent(new Event('change',{bubbles:true}));
          menu.hidden=true;
          sync();
        };
        menu.append(item);
      });
    };
    btn.onclick=e=>{
      e.stopPropagation();
      const was=menu.hidden;
      all('.cselect-menu').forEach(m=>m.hidden=true);
      if(was){sync();menu.hidden=false;}
    };
    document.addEventListener('mousedown',e=>{if(!wrap.contains(e.target))menu.hidden=true});
    sel.parentNode.insertBefore(wrap,sel);
    wrap.append(btn,menu,sel);
    sync();
  });
  const upd=$('check-update');
  if(upd)upd.onclick=async()=>{
    upd.disabled=true;upd.textContent='Checking…';
    try{
      const r=await fetch('https://api.github.com/repos/Ankesh-Kumawat/Swar/releases/latest');
      if(!r.ok)throw new Error();
      const d=await r.json();
      const tag=d.tag_name||'v0.2.0';
      toast(tag==='v0.2.0'?'Swar is up to date (v0.2.0)':`New version ${tag} available on GitHub!`);
    }catch{toast('Could not check for updates')}
    upd.disabled=false;upd.textContent='Check for updates';
  };
  $('style').onchange=()=>save({style:$('style').value});
  $('device').onchange=()=>save({mic:$('device').value});
  all('[data-setting]').forEach(b=>b.onchange=()=>{
    const key=b.dataset.setting,val=b.checked;
    if(key==='history'&&historyItems.length){
      b.checked=!val;
      confirmAction(val?'Start a new history?':'Delete saved history?',val?'Current session notes will be cleared. Only new dictations will be saved on this PC.':'Saved transcripts will be deleted. Future notes will last until you quit.',val?'Enable':'Delete',()=>save({history:val}));
    }else save({[key]:val});
  });
  $('quit').onclick=()=>send('quit');
  document.addEventListener('visibilitychange',animate);
  updateText();
}
window.swar=e=>{
  if(e.type==='check'){
    if(hud || (langs.length>0&&cfg&&$('language').textContent.trim()))send('checked',{hud});
    return;
  }
  if(!hud){
    if(e.type==='init'){
      langs=e.languages;historyItems=e.history;devices=e.devices;
      modelPacks=e.models||[];modelsDir=e.modelsDir||'';
      applySettings(e.settings,e.keyError);return;
    }
    if(e.type==='models'){modelPacks=e.models||[];modelsDir=e.dir||modelsDir;if(page==='models')renderModels();return}
    if(e.type==='model_progress'){
      modelProgress[e.file]={downloaded:e.downloaded,total:e.total,done:e.done,error:e.error};
      if(e.done&&!e.error)toast(`Downloaded ${e.file}`);
      if(e.done&&e.error)toast(`${e.file}: ${e.error}`);
      if(page==='models')renderModels();
      return;
    }
    if(e.type==='settings'){applySettings(e.settings,e.keyError);return}
    if(e.type==='devices'){devices=e.devices;renderDevices();return}
    if(e.type==='history'){historyItems=e.items;if(page==='history')renderHistory();return}
    if(e.type==='toast'){toast(e.text);return}
    if(e.type==='hidden'){locked=e.value;animate();return}
  }
  liveEvent(e);
  if(hud&&['start','cancel','cycle'].includes(e.type))reportHudBounds();
};
if(hud)window.addEventListener('resize',reportHudBounds);
if(!hud)bindControls();
send('ready',{hud});
