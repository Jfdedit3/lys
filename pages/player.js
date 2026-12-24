/* The video player of Lys. Runs in every frame of every site while the setting is on.
   It notices the videos that play, and offers to show them with its own controls. The video is never moved in the
   page, which would break it: it goes to the top layer of the browser, over everything else. */
(T=>{
  // The setting and the menu can both add it.
  const ONCE=Symbol.for('lys-player');
  if(document[ONCE])return;
  Object.defineProperty(document,ONCE,{value:true});
  if(!self.HTMLVideoElement||!HTMLElement.prototype.showPopover||!Document.prototype.hasOwnProperty('adoptedStyleSheets'))return;
  const MARK='data-lys-player',AROUND='data-lys-around',proto=HTMLMediaElement.prototype;
  const SPEEDS=[.25,.5,.75,1,1.25,1.5,1.75,2,2.5,3];
  const sheet=text=>{const s=new CSSStyleSheet;s.replaceSync(text);return s};
  // Sites often set the size of their video all the time, hence the `!important`.
  const over=sheet(`video[${MARK}]{position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;
    min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;margin:0!important;padding:0!important;
    border:0!important;outline:0!important;transform:none!important;translate:none!important;scale:none!important;rotate:none!important;
    clip-path:none!important;filter:none!important;object-fit:contain!important;background:#000!important;
    display:block!important;opacity:1!important;visibility:visible!important;transition:none!important}
    video[${MARK}]::backdrop{background:#000}`);
  // For the page around a frame: only the frame shows, whatever the site draws over it.
  const front=sheet(`:root[${AROUND}] *{visibility:hidden!important}
    [${AROUND}]{transform:none!important;translate:none!important;scale:none!important;rotate:none!important;perspective:none!important;
    filter:none!important;backdrop-filter:none!important;clip-path:none!important;mask:none!important;contain:none!important;container-type:normal!important;
    will-change:auto!important;opacity:1!important;overflow:visible!important;animation:none!important;transition:none!important}
    :root[${AROUND}]{overflow:hidden!important}
    :root[${AROUND}] iframe[${MARK}]{visibility:visible!important;position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;
    min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;margin:0!important;padding:0!important;border:0!important;
    transform:none!important;translate:none!important;scale:none!important;clip-path:none!important;opacity:1!important;background:#000!important;
    z-index:2147483647!important;pointer-events:auto!important;transition:none!important}`);
  const look=sheet(`:host{all:initial!important}
    *{box-sizing:border-box}
    button{all:unset;box-sizing:border-box;display:grid;place-items:center;height:38px;min-width:38px;padding:0 8px;border-radius:10px;color:#fff;font:600 13px 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;cursor:pointer}
    button:hover{background:#ffffff26}button:focus-visible,input:focus-visible{outline:2px solid #fff;outline-offset:1px}
    svg{width:20px;height:20px;fill:currentColor;pointer-events:none}
    [hidden]{display:none!important}
    .offer{position:fixed;display:flex;gap:6px;height:34px;padding:0 12px;background:#141216e6;box-shadow:0 2px 12px #0008;align-items:center;transform:translateX(-50%);z-index:2147483647}
    .offer:hover{background:#2a262e}.offer svg{width:16px;height:16px}
    .player{position:fixed;inset:0;display:flex;flex-direction:column;justify-content:space-between;color:#fff;font:14px 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;user-select:none}
    .top,.bottom{transition:opacity .18s;padding:14px 18px}
    .top{display:flex;align-items:center;gap:10px;background:linear-gradient(#000b,#0000)}
    .bottom{background:linear-gradient(#0000,#000c)}
    .title{flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-weight:600}
    .screen{flex:1;display:grid;place-items:center}
    .said{padding:10px 18px;border-radius:14px;background:#000a;font-size:18px;font-weight:600;opacity:0;transition:opacity .2s}
    .said.on{opacity:1}
    .row{display:flex;align-items:center;gap:4px}.gap{flex:1}
    .time{padding:0 8px;font-variant-numeric:tabular-nums;white-space:nowrap}
    input{appearance:none;height:18px;margin:0;background:none;cursor:pointer;--part:0%}
    input::-webkit-slider-runnable-track{height:4px;border-radius:2px;background:linear-gradient(90deg,#fff var(--part),#ffffff4d var(--part))}
    input::-webkit-slider-thumb{appearance:none;width:14px;height:14px;margin-top:-5px;border-radius:50%;background:#fff}
    .seek{width:100%}.volume{width:90px}
    .player.idle{cursor:none}.idle .top,.idle .bottom{opacity:0;pointer-events:none}
    @media(max-width:860px){.volume,.wide{display:none}.top,.bottom{padding:8px}}
    @media(max-width:560px){.time{display:none}}@media(max-width:400px){.jump{display:none}}`);
  const ICONS={
    video:'M4 5h16v14H4zM10 8.5v7l6-3.5z',play:'M7 4.5v15l13-7.5z',pause:'M6 5h4v14H6zM14 5h4v14h-4z',
    back:'M11 6v12l-8-6zM20 6v12l-8-6z',forward:'M4 6v12l8-6zM13 6v12l8-6z',
    sound:'M4 9v6h4l5 4V5L8 9zM16 8.5a5 5 0 0 1 0 7v-7z',muted:'M4 9v6h4l5 4V5L8 9zM15.5 9l1.2-1.2L19 10.1l2.3-2.3L22.5 9l-2.3 2.3 2.3 2.3-1.2 1.2L19 12.5l-2.3 2.3-1.2-1.2 2.3-2.3z',
    float:'M3 5h18v14H3zM5 7v10h14V7zM12 11h6v5h-6z',full:'M4 4h6v2H6v4H4zM14 4h6v6h-2V6h-4zM4 14h2v4h4v2H4zM18 14h2v6h-6v-2h4z',
    next:'M4 7h11v10H4zM17 9h2v10H7v-2h10z',close:'M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4z',
  };
  // Without innerHTML, which many sites forbid.
  const el=(name,attributes,...inside)=>{
    const e=document.createElement(name);
    for(const [k,v] of Object.entries(attributes||{}))if(k.startsWith('on'))e.addEventListener(k.slice(2),v);else e.setAttribute(k,v);
    e.append(...inside);
    return e;
  };
  const draw=(place,name)=>{
    const space='http://www.w3.org/2000/svg',svg=document.createElementNS(space,'svg'),path=document.createElementNS(space,'path');
    svg.setAttribute('viewBox','0 0 24 24');path.setAttribute('d',ICONS[name]);path.setAttribute('fill-rule','evenodd');
    svg.append(path);place.replaceChildren(svg);
    return place;
  };
  const key=(icon,text,use,more='')=>draw(el('button',{title:text,'aria-label':text,class:more,onclick:e=>{if(e.isTrusted)use()}}),icon);
  // Nothing of the site can reach inside.
  const box=()=>{const host=document.createElement('lys-player'),root=host.attachShadow({mode:'closed'});root.adoptedStyleSheets=[look];return {host,root}};

  // Detection. Events of a media element do not bubble, but they can be captured. In the parts of a page that hide
  // their content, only the call to play() shows.
  const known=new Set;
  const usable=v=>v.isConnected&&v.videoWidth>0&&v.readyState>0;
  const place=v=>{const r=v.getBoundingClientRect();return {left:Math.max(r.left,0),top:Math.max(r.top,0),right:Math.min(r.right,innerWidth),bottom:Math.min(r.bottom,innerHeight)}};
  const area=v=>{const r=place(v);return Math.max(r.right-r.left,0)*Math.max(r.bottom-r.top,0)};
  // Moving pictures and backgrounds are videos too.
  const isPicture=v=>v.loop&&(v.muted||!v.volume);
  const videos=()=>{
    for(const v of known)if(!v.isConnected&&v!==shown)known.delete(v);
    return [...known].filter(v=>usable(v)&&!isPicture(v)).sort((a,b)=>a.paused-b.paused||area(b)-area(a));
  };
  const note=v=>{
    if(!(v instanceof HTMLVideoElement)||known.has(v))return;
    known.add(v);
    let first=true;
    const seen=()=>{
      const r=place(v);
      if(!T.offer||!usable(v)||isPicture(v)||r.right-r.left<200||r.bottom-r.top<110)return;
      tellLys();
      if(first&&!shown&&!document.fullscreenElement)show(v,6000);
      first=false;
    };
    v.addEventListener('playing',seen);
    if(!v.paused)seen();
  };
  for(const name of ['play','playing'])addEventListener(name,e=>note(e.composedPath()[0]),true);
  // Lys shows a button in its address bar. Only the page can talk to Lys, so each frame tells the one around it.
  const SEEN='lys-player-seen',leads=new Set;
  const tellLys=()=>{if(self===top)self.chrome?.webview?.postMessage('nav-video');else parent.postMessage(SEEN,'*')};
  addEventListener('message',e=>{
    if(e.data!==SEEN||!e.source||e.source===self)return;
    e.stopImmediatePropagation();
    leads.delete(e.source);leads.add(e.source);
    if(T.offer)tellLys();
  });
  addEventListener('pageshow',e=>{if(e.persisted&&(videos().length||leads.size)&&T.offer)tellLys()});
  const play=proto.play;
  proto.play=new Proxy(play,{apply(f,v,args){note(v);return Reflect.apply(f,v,args)}});

  // The button that shows over a video while the mouse is on it.
  let offer=null,offered=null,shown=null,timer=0;
  const hide=()=>{clearTimeout(timer);offer?.host.remove();offered=null};
  const show=(v,time=2500)=>{
    if(!offer){
      offer=box();
      offer.button=key('video',T.video_player,()=>{const v=offered;hide();if(v)open(v)},'offer');
      offer.button.append(T.video_player);
      offer.root.append(offer.button);
    }
    const r=place(v);
    offer.button.style.left=(r.left+r.right)/2+'px';
    offer.button.style.top=r.top+10+'px';
    if(offered!==v||!offer.host.isConnected){offered=v;document.documentElement.append(offer.host)}
    clearTimeout(timer);
    timer=setTimeout(hide,time);
  };
  let last=0;
  addEventListener('pointermove',e=>{
    if(!T.offer||!e.isTrusted||e.pointerType==='touch'||shown||!known.size||e.timeStamp-last<80)return;
    last=e.timeStamp;
    const on=v=>{const r=place(v);return (!v.paused||v.currentTime>0)&&r.right-r.left>=300&&r.bottom-r.top>=160&&e.clientX>=r.left&&e.clientX<=r.right&&e.clientY>=r.top&&e.clientY<=r.bottom};
    const v=document.fullscreenElement?null:videos().find(on);
    if(v)show(v);else if(offered)hide();
  },{capture:true,passive:true});
  addEventListener('scroll',()=>offered&&hide(),{capture:true,passive:true});

  // Player
  const clock=s=>{
    if(!Number.isFinite(s))s=0;
    s=Math.floor(s);
    const two=n=>String(n).padStart(2,'0'),h=Math.floor(s/3600),m=Math.floor(s/60)%60;
    return h?`${h}:${two(m)}:${two(s%60)}`:`${m}:${two(s%60)}`;
  };
  let close=()=>{};
  // Gives the keyboard to the player, here or in the frame that holds it.
  let takeKeys=()=>{};
  // Told when the player closes.
  let ends=[];
  const open=v=>{
    close();hide();
    const root=v.getRootNode();
    if(!('adoptedStyleSheets' in root))return false;
    // A page of its own holds the keyboard until the player closes, even if the video changes.
    const before={controls:v.controls,focus:document.activeElement,popover:v.getAttribute('popover'),overflow:document.documentElement.style.overflow};
    const {host,root:inside}=box(),stop=new AbortController,on=(target,name,f,more)=>target.addEventListener(name,f,{signal:stop.signal,...more});
    const said=el('div',{class:'said',role:'status'}),time=el('span',{class:'time'});
    let quiet=0,idle=0,dragging=false;
    const say=text=>{said.textContent=text;said.classList.add('on');clearTimeout(quiet);quiet=setTimeout(()=>said.classList.remove('on'),700)};
    const isLive=()=>!Number.isFinite(v.duration);
    const toggle=()=>{if(v.paused)play.call(v).catch(()=>{});else v.pause()};
    const jump=s=>{if(isLive())return;v.currentTime=Math.min(Math.max(v.currentTime+s,0),v.duration);say((s>0?'+':'−')+Math.abs(s)+' s')};
    const setVolume=x=>{v.volume=Math.min(Math.max(x,0),1);v.muted=!v.volume;say(Math.round(v.volume*100)+' %')};
    const setSpeed=step=>{
      const near=SPEEDS.reduce((a,b)=>Math.abs(b-v.playbackRate)<Math.abs(a-v.playbackRate)?b:a);
      v.playbackRate=step?SPEEDS[Math.min(Math.max(SPEEDS.indexOf(near)+step,0),SPEEDS.length-1)]:1;
      say('×'+v.playbackRate);
    };
    const full=()=>{if(document.fullscreenElement)document.exitFullscreen();else document.documentElement.requestFullscreen().catch(()=>{})};
    const float=()=>{v.disablePictureInPicture=false;v.requestPictureInPicture().then(()=>close(),()=>say(T.no_video))};
    const other=()=>{const all=[...known].filter(x=>usable(x)&&(!isPicture(x)||x===v));return all[(all.indexOf(v)+1)%all.length]};
    const next=()=>{const x=other();if(x&&x!==v){v.pause();open(x);play.call(x).catch(()=>{})}};

    const playKey=key('pause',T.player_toggle,toggle),soundKey=key('sound',T.mute,()=>{v.muted=!v.muted});
    const slower=key('back',T.player_slower,()=>setSpeed(-1),'wide'),faster=key('forward',T.player_faster,()=>setSpeed(1),'wide');
    const speed=el('button',{title:T.speed,'aria-label':T.speed,onclick:e=>e.isTrusted&&setSpeed(0)});
    slower.replaceChildren('−');faster.replaceChildren('+');
    const nextKey=key('next',T.player_next_video,next);
    const seek=el('input',{type:'range',class:'seek',min:0,max:1000,step:1,'aria-label':T.player_position});
    const volume=el('input',{type:'range',class:'volume',min:0,max:100,step:1,'aria-label':T.player_volume});
    on(seek,'input',e=>{if(e.isTrusted&&!isLive()){dragging=true;v.currentTime=seek.value/1000*v.duration;refresh()}});
    on(seek,'change',()=>dragging=false);
    on(volume,'input',e=>e.isTrusted&&setVolume(volume.value/100));
    const keys=[playKey,key('back',T.player_back,()=>jump(-10),'jump'),key('forward',T.player_forward,()=>jump(10),'jump'),soundKey,volume,time,el('span',{class:'gap'}),slower,speed,faster,nextKey];
    if(document.pictureInPictureEnabled)keys.push(key('float',T.float_video,float));
    if(document.fullscreenEnabled)keys.push(key('full',T.full_screen,full));
    const player=el('div',{class:'player',role:'dialog','aria-label':T.video_player,tabindex:-1},
      el('div',{class:'top'},el('span',{class:'title'},navigator.mediaSession?.metadata?.title||document.title),key('close',T.close,()=>close())),
      el('div',{class:'screen',onclick:e=>e.isTrusted&&toggle(),ondblclick:e=>e.isTrusted&&document.fullscreenEnabled&&full()},said),
      el('div',{class:'bottom'},seek,el('div',{class:'row'},...keys)));
    inside.append(player);

    const refresh=()=>{
      const live=isLive(),part=live||!v.duration?0:v.currentTime/v.duration;
      if(!dragging)seek.value=part*1000;
      seek.style.setProperty('--part',part*100+'%');
      seek.setAttribute('aria-valuetext',clock(v.currentTime));
      seek.hidden=live;
      time.textContent=live?T.player_live:clock(v.currentTime)+' / '+clock(v.duration);
      const level=v.muted?0:v.volume*100;
      volume.value=level;volume.style.setProperty('--part',level+'%');
      if(playKey.state!==v.paused)draw(playKey,(playKey.state=v.paused)?'play':'pause');
      if(soundKey.state!==!level)draw(soundKey,(soundKey.state=!level)?'muted':'sound');
      speed.textContent='×'+v.playbackRate;
      const x=other();
      nextKey.hidden=!x||x===v;
    };
    const wake=()=>{
      player.classList.remove('idle');
      clearTimeout(idle);
      idle=setTimeout(()=>{if(!v.paused&&!dragging)player.classList.add('idle')},2600);
    };
    // The one that comes last is above. Full screen takes that place, so both are shown again after it.
    const raise=()=>{for(const e of [v,host]){if(e.matches(':popover-open'))e.hidePopover();e.showPopover()}player.focus({preventScroll:true})};

    close=()=>{
      close=()=>{};
      stop.abort();clearTimeout(quiet);clearTimeout(idle);clearInterval(watch);
      if(document.fullscreenElement===document.documentElement)document.exitFullscreen().catch(()=>{});
      host.remove();
      try{if(v.matches(':popover-open'))v.hidePopover()}catch{}
      v.removeAttribute(MARK);
      if(before.popover===null)v.removeAttribute('popover');else v.setAttribute('popover',before.popover);
      v.controls=before.controls;
      document.documentElement.style.overflow=before.overflow;
      root.adoptedStyleSheets=[...root.adoptedStyleSheets].filter(s=>s!==over);
      shown=null;takeKeys=()=>{};
      for(const f of ends.splice(0))f();
      before.focus?.focus?.({preventScroll:true});
    };
    const watch=setInterval(()=>{
      // The site took the video away, or closed what holds it.
      if(!v.isConnected||!v.matches(':popover-open')||!host.isConnected)close();else refresh();
    },500);

    shown=v;
    const focus=()=>{window.focus();player.blur();player.focus({preventScroll:true})};
    // The frames around take the focus a moment later, from other processes.
    takeKeys=()=>{focus();for(const time of [60,180])setTimeout(()=>{if(shown===v&&!document.hasFocus())focus()},time)};
    root.adoptedStyleSheets=[...root.adoptedStyleSheets,over];
    v.setAttribute(MARK,'');v.setAttribute('popover','manual');v.controls=false;
    host.setAttribute('popover','manual');
    // The host covers the page, so the site gets none of the clicks.
    for(const [k,x] of Object.entries({position:'fixed',inset:'0',width:'100vw',height:'100vh',margin:'0',padding:'0',border:'0',background:'none',overflow:'hidden'}))host.style.setProperty(k,x,'important');
    document.documentElement.append(host);
    document.documentElement.style.overflow='hidden';
    try{raise()}catch{close();return false}
    for(const name of ['timeupdate','play','pause','volumechange','ratechange','durationchange','seeked'])on(v,name,refresh);
    on(document,'fullscreenchange',()=>{try{raise()}catch{close()}});
    on(host,'pointermove',wake);on(host,'pointerdown',()=>{wake();if(!document.hasFocus())takeKeys()});
    // Before the shortcuts of the site.
    on(window,'keydown',e=>{
      if(!e.isTrusted||e.ctrlKey||e.altKey||e.metaKey)return;
      const range=inside.activeElement?.type==='range',button=inside.activeElement?.tagName==='BUTTON';
      const uses={Escape:()=>document.fullscreenElement?document.exitFullscreen():close(),k:toggle,m:()=>{v.muted=!v.muted},f:()=>document.fullscreenEnabled&&full(),
        ArrowLeft:()=>jump(-5),ArrowRight:()=>jump(5),j:()=>jump(-10),l:()=>jump(10),ArrowUp:()=>setVolume(v.volume+.05),ArrowDown:()=>setVolume(v.volume-.05),
        '<':()=>setSpeed(-1),'>':()=>setSpeed(1),n:next};
      if(!button)uses[' ']=toggle;
      e.stopImmediatePropagation();
      if(e.key==='Tab'||range&&e.key.startsWith('Arrow')||button&&(e.key===' '||e.key==='Enter'))return wake();
      const use=uses[e.key.length===1?e.key.toLowerCase():e.key];
      if(use){e.preventDefault();use();if(shown)wake()}
    },{capture:true});
    for(const name of ['keyup','keypress'])on(window,name,e=>e.isTrusted&&e.stopImmediatePropagation(),{capture:true});
    refresh();wake();
    return true;
  };

  // Sent by the menu of Lys, which gets `ok` or `none`. A video of another site is in a frame, which has this script too.
  // It answers `open`, `closed` or nothing, then `closed` once its player is over.
  const ASK='lys-player-open';
  const press=()=>{
    if(shown){close();return 'closed'}
    document.querySelectorAll('video').forEach(note);
    const v=videos()[0];
    return v&&open(v)?'open':'';
  };
  // What a site draws over its frame would hide the player inside, so the rest of the page is hidden meanwhile. Not with
  // a popover: the engine crashes when a frame in the top layer has just left the full screen. Only a frame that Lys has
  // just asked gets there.
  let lower=()=>{};
  const lift=(w,port)=>{
    lower();
    const f=[...document.querySelectorAll('iframe')].find(f=>f.contentWindow===w);
    if(!f)return;
    const around=[],stop=new AbortController;
    for(let e=f.parentElement;e;e=e.parentElement)around.push(e);
    lower=()=>{
      lower=()=>{};takeKeys=()=>{};
      stop.abort();
      f.removeAttribute(MARK);
      for(const e of around)e.removeAttribute(AROUND);
      document.adoptedStyleSheets=[...document.adoptedStyleSheets].filter(s=>s!==front);
      for(const f of ends.splice(0))f();
    };
    document.adoptedStyleSheets=[...document.adoptedStyleSheets,front];
    f.setAttribute(MARK,'');
    for(const e of around)e.setAttribute(AROUND,'');
    takeKeys=()=>{f.focus({preventScroll:true});port.postMessage('keys')};
    // Another page in the frame has no player.
    f.addEventListener('load',()=>lower(),{signal:stop.signal});
    addEventListener('keydown',e=>{
      if(e.key!=='Escape'||!e.isTrusted||document.fullscreenElement)return;
      e.preventDefault();e.stopImmediatePropagation();
      pressFrames();lower();
    },{capture:true,signal:stop.signal});
  };
  const pressFrames=async()=>{
    // The frames that told of a video come first, the last one before the others.
    const large=[...document.querySelectorAll('iframe')].filter(f=>f.contentWindow&&area(f)>=200*110).sort((a,b)=>area(b)-area(a)).slice(0,8);
    for(const f of new Set([...[...leads].reverse(),...large.map(f=>f.contentWindow)])){
      if(f.closed){leads.delete(f);continue}
      const {port1,port2}=new MessageChannel;
      let answered=false;
      const answer=new Promise(r=>{
        port1.onmessage=e=>{if(answered){if(e.data==='closed')lower()}else{answered=true;r(e.data)}};
        setTimeout(r,leads.has(f)?3000:700,'');
      });
      f.postMessage(ASK,'*',[port2]);
      const a=await answer;
      if(a==='open')lift(f,port1);
      if(a==='open'||a==='closed')return a;
    }
    return '';
  };
  addEventListener('lys-player',async e=>{const answer=e.detail;if(typeof answer==='function'){const a=press()||await pressFrames();if(a==='open')takeKeys();answer(a?'ok':'none')}});
  // At worst, a site opens the player over its own frame.
  addEventListener('message',async e=>{
    if(e.data!==ASK||self===top||e.source!==parent||!e.ports[0])return;
    e.stopImmediatePropagation();
    const port=e.ports[0],a=press()||await pressFrames();
    port.onmessage=e=>{if(e.data==='keys')takeKeys()};
    port.postMessage(a);
    if(a==='open')ends.push(()=>port.postMessage('closed'));
  });
})
