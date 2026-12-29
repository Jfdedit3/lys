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
  // The video under a picture of Anime4K, which must not go to the screen as well: two full pictures, one over the other,
  // hold up the whole screen with some cards.
  const DRAWN='data-lys-drawn',DRAW=`video[${DRAWN}][${DRAWN}]{opacity:0!important}`;
  const FILLS='data-lys-fills';
  const over=sheet(`${DRAW}video[${MARK}]{position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;
    min-width:0!important;min-height:0!important;max-width:none!important;max-height:none!important;margin:0!important;padding:0!important;
    border:0!important;outline:0!important;transform:none!important;translate:none!important;scale:none!important;rotate:none!important;
    clip-path:none!important;filter:none!important;object-fit:contain!important;background:#000!important;
    display:block!important;opacity:1!important;visibility:visible!important;transition:none!important}
    video[${MARK}][${FILLS}=cover]{object-fit:cover!important}video[${MARK}][${FILLS}=fill]{object-fit:fill!important}
    video[${MARK}]::backdrop{background:#000}
    video[${MARK}=controls]::-webkit-media-text-track-container{transform:translateY(-84px)!important}`);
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
  // The player in the place of the one of the site: what that one draws is hidden, but the subtitles.
  const PLACE='data-lys-place',VEILED='data-lys-veiled';
  const CAPTIONS='.ytp-caption-window-container,.jw-captions,.vjs-text-track-display,.plyr__captions,.shaka-text-container,.vds-captions,.art-subtitle,.dplayer-subtitle,.fp-captions,.mejs__captions-layer,.player-timedtext,.atvwebplayersdk-captions-overlay,.libassjs-text';
  const instead=sheet(`${DRAW}[${PLACE}=static]{position:relative!important}
    [${PLACE}] *,[${VEILED}],[${VEILED}] *{visibility:hidden!important}
    [${PLACE}] lys-player,[${PLACE}] video[${PLACE}],[${PLACE}] :is(${CAPTIONS}),[${PLACE}] :is(${CAPTIONS}) *{visibility:visible!important}`);
  const look=sheet(`:host(:not([placed])){all:initial!important}:host([placed]){all:initial}
    *{box-sizing:border-box}
    button{all:unset;box-sizing:border-box;position:relative;display:grid;place-items:center;height:38px;min-width:38px;padding:0 8px;border-radius:10px;color:#fff;font:600 13px 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;cursor:pointer;transition:background .12s}
    button:hover{background:#ffffff26}button:active{background:#ffffff40}button:focus-visible,input:focus-visible{outline:2px solid #fff;outline-offset:1px}
    svg{width:22px;height:22px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round;pointer-events:none}svg.solid{fill:currentColor}
    [hidden]{display:none!important}
    .offer{position:fixed;display:flex;gap:6px;height:36px;padding:0 14px 0 10px;border-radius:18px;background:#141216e6;box-shadow:0 0 0 1px #ffffff1f,0 4px 16px #0008;align-items:center;transform:translateX(-50%);z-index:2147483647}
    .offer:hover{background:#2a262e}.offer svg{width:18px;height:18px}
    .player{position:fixed;inset:0;container-type:size;outline:0;display:flex;flex-direction:column;justify-content:space-between;direction:ltr;color:#fff;font:14px 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;user-select:none}
    .top,.bottom{transition:opacity .18s;padding:14px 18px}
    .top{display:flex;align-items:center;gap:10px;padding-bottom:40px;margin-bottom:-26px;background:linear-gradient(#000b,#0000)}
    .bottom{padding-top:40px;margin-top:-26px;background:linear-gradient(#0000,#000c)}
    /* The shade goes further than what is on it, and lets the clicks through. */
    .top,.bottom{pointer-events:none}.top>*,.bottom>*{pointer-events:auto}
    .title{flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-size:15px;font-weight:600;text-shadow:0 1px 3px #000a}
    .turn{position:absolute;inset:0;background:#000;opacity:0;pointer-events:none;transition:opacity .28s;z-index:1}
    .turn.on{opacity:1}
    .screen{flex:1;min-height:0;display:grid;place-items:center}
    .said{padding:10px 18px;border-radius:14px;background:#000b;font-size:18px;font-weight:600;opacity:0;transition:opacity .2s;z-index:1}
    .said.on{opacity:1}
    .pulse,.wheel{position:absolute;inset:0;margin:auto}.pulse{display:grid;place-items:center;width:76px;height:76px;border-radius:50%;background:#000a;opacity:0;pointer-events:none}.pulse svg{width:34px;height:34px}
    /* Only for a wait that lasts. */
    .wheel{width:52px;height:52px;border-radius:50%;border:4px solid #ffffff40;border-top-color:#fff;opacity:0;pointer-events:none}
    .busy .wheel{opacity:1;transition:opacity .2s .4s;animation:spin .9s linear infinite}
    @keyframes spin{to{transform:rotate(1turn)}}
    .row{display:flex;align-items:center;gap:4px}.gap{flex:1}
    .jump span{position:absolute;inset:0;display:grid;place-items:center;padding-top:1px;font-size:8.5px;font-weight:700;pointer-events:none}.jump svg{width:26px;height:26px;stroke-width:1.6}
    .time{font-weight:500;font-variant-numeric:tabular-nums;white-space:nowrap}
    input{appearance:none;height:18px;margin:0;background:none;cursor:pointer;--part:0;--load:0}
    input::-webkit-slider-runnable-track{height:4px;border-radius:3px;--at:calc(7px + (100% - 14px)*var(--part));--to:max(var(--at),100%*var(--load));background:linear-gradient(90deg,#fff var(--at),#ffffff80 var(--at) var(--to),#ffffff40 var(--to))}
    input::-webkit-slider-thumb{appearance:none;width:14px;height:14px;margin-top:-5px;border-radius:50%;background:#fff;box-shadow:0 1px 4px #0008}
    .line{position:relative}
    .seek{display:block;width:100%}.seek::-webkit-slider-runnable-track{transition:height .12s}.seek::-webkit-slider-thumb{transform:scale(0);transition:transform .12s,margin .12s}
    .seek:is(:hover,:active,:focus-visible)::-webkit-slider-runnable-track{height:6px}.seek:is(:hover,:active,:focus-visible)::-webkit-slider-thumb{margin-top:-4px;transform:none}
    .at{position:absolute;bottom:24px;left:0;padding:4px 9px;border-radius:8px;background:#1b181df2;font-size:13px;font-weight:600;font-variant-numeric:tabular-nums;transform:translateX(-50%);pointer-events:none}
    .volume{width:90px}
    .menu{position:absolute;right:18px;bottom:66px;display:flex;flex-direction:column;gap:1px;min-width:150px;max-width:calc(100% - 24px);max-height:calc(100% - 80px);overflow:auto;scrollbar-width:thin;scrollbar-color:#ffffff4d #0000;padding:6px;border-radius:14px;background:#1b181df5;box-shadow:0 0 0 1px #ffffff1a,0 8px 30px #000b;animation:rise .14s ease-out;z-index:2}
    @keyframes rise{from{opacity:0;transform:translateY(6px)}}
    .menu .group{flex:none;padding:8px 12px 4px;font-size:12px;opacity:.7}
    .menu button{flex:none;display:flex;gap:10px;height:36px;padding:0 14px 0 12px;font-weight:500}
    .menu [role=menuitemradio]::before{content:'';flex:none;width:5px;height:10px;margin:-3px 4px 0 3px;border:solid #0000;border-width:0 2px 2px 0;transform:rotate(45deg)}
    .menu [role=menuitemradio][aria-checked=true]{font-weight:700}.menu [role=menuitemradio][aria-checked=true]::before{border-color:#fff}
    .menu .value{margin-left:auto;padding-left:22px;opacity:.7}
    .menu .more::after,.menu .return::before{content:'';flex:none;width:7px;height:7px;border:solid;border-width:2px 2px 0 0;opacity:.7;transform:rotate(45deg)}
    .menu .return{margin-bottom:4px;font-weight:700}.menu .return::before{margin-left:3px;transform:rotate(-135deg)}
    .menu [role=menuitemcheckbox]::after{content:'';flex:none;width:32px;height:18px;margin-left:auto;border-radius:9px;background:radial-gradient(circle at 9px 50%,#fff 6px,#0000 6.5px) #ffffff40}
    .menu [role=menuitemcheckbox][aria-checked=true]::after{background:radial-gradient(circle at 23px 50%,#1b181d 6px,#0000 6.5px) #fff}
    .subtitles{position:absolute;left:8%;right:8%;bottom:34px;text-align:center;font-size:calc(clamp(16px,3.2cqw,40px)*var(--size,1));line-height:1.35;white-space:pre-line;pointer-events:none;transition:bottom .18s}
    .subtitles span{padding:2px 10px;border-radius:6px;background:#000b;box-decoration-break:clone;-webkit-box-decoration-break:clone}.player:not(.idle) .subtitles{bottom:92px}
    .subtitles.bare span{background:none;text-shadow:0 0 3px #000,0 0 3px #000,0 1px 6px #000,0 2px 10px #000}
    .player.idle{cursor:none}.idle .top,.idle .bottom{opacity:0}.idle .top>*,.idle .bottom>*{pointer-events:none}
    canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;z-index:-1;pointer-events:none;animation:draw 1s linear infinite}canvas.off{visibility:hidden;animation:none}
    /* Never quite opaque, or the engine hands the canvas to the screen on its own, at the pace of the film: the mouse then
       moves at that pace too, or stops. */
    @keyframes draw{from{opacity:.999}to{opacity:.998}}
    .row [aria-pressed=true]{background:#ffffff33}
    .inline{position:absolute}.inline .top,.inline .bottom{padding:8px 12px}.inline .top{padding-bottom:28px;margin-bottom:-20px}.inline .bottom{padding-top:28px;margin-top:-20px}.inline .menu{bottom:56px;max-height:calc(100% - 64px)}
    @container(max-width:500px){.anime{display:none}}
    @container(max-width:860px){.volume,.wide{display:none}.top,.bottom{padding:8px}}
    @container(max-width:560px){.time{display:none}}@container(max-width:400px){.jump,.float{display:none}}
    @media(prefers-reduced-motion:reduce){.menu{animation:none}.wheel{animation-duration:3s!important}}${T.touch?`
    /* For fingers: larger, and without what the buttons of a phone already do. */
    button{height:46px;min-width:46px}button:hover{background:none}svg{width:25px;height:25px}.offer{height:44px;border-radius:22px;font-size:14px}
    .player{touch-action:manipulation;-webkit-tap-highlight-color:transparent}.volume{display:none}
    .seek{height:30px}.seek::-webkit-slider-thumb,.seek:is(:hover,:active,:focus-visible)::-webkit-slider-thumb{width:18px;height:18px;margin-top:-7px;transform:none}
    .menu button{height:46px;font-size:15px}.jump span{font-size:9.5px}.jump svg{width:30px;height:30px}
    @container(max-width:860px){.time{display:block;height:30px;padding:0 4px}}
    @container(max-width:560px){.top,.bottom{padding:4px 6px}.sound{display:none}.row{gap:0}.row button{min-width:40px;padding:0 4px}}
    @container(max-width:400px){.jump{display:grid}.time{font-size:12px}}`:''}`);
  // Lines, but for those of SOLID which are filled too.
  const ICONS={
    video:'M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM10 9v6l5-3z',
    play:'M8 5.5v13L18.5 12z',pause:'M7 5.5h2.5v13H7zM14.5 5.5H17v13h-2.5z',
    back:'M4 4.5v5h5M4.6 9.5A8 8 0 1 1 4 13',forward:'M20 4.5v5h-5M19.4 9.5A8 8 0 1 0 20 13',
    sound:'M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11',low:'M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6',
    muted:'M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5',
    float:'M21 10.5V7a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h5M14 14h7v5h-7z',
    full:'M4 9V5.5A1.5 1.5 0 0 1 5.5 4H9M15 4h3.5A1.5 1.5 0 0 1 20 5.5V9M20 15v3.5a1.5 1.5 0 0 1-1.5 1.5H15M9 20H5.5A1.5 1.5 0 0 1 4 18.5V15',
    small:'M9 4v3.5A1.5 1.5 0 0 1 7.5 9H4M20 9h-3.5A1.5 1.5 0 0 1 15 7.5V4M15 20v-3.5a1.5 1.5 0 0 1 1.5-1.5H20M4 15h3.5A1.5 1.5 0 0 1 9 16.5V20',
    site:'M5 4.5h14a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-11a2 2 0 0 1 2-2zM3 9h18',
    language:'M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM7 15h5M15 15h2M7 11h2M12 11h5',
    settings:'M4 7h7M16 7h4M11 7a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0M4 17h3M12 17h8M7 17a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0',
    next:'M6.5 6v12l9-6zM18.5 6v12',close:'M6 6l12 12M18 6 6 18',
  };
  const SOLID=['play','pause','next'];
  // Without innerHTML, which many sites forbid.
  const el=(name,attributes,...inside)=>{
    const e=document.createElement(name);
    for(const [k,v] of Object.entries(attributes||{}))if(k.startsWith('on'))e.addEventListener(k.slice(2),v);else e.setAttribute(k,v);
    e.append(...inside);
    return e;
  };
  const draw=(place,name)=>{
    const space='http://www.w3.org/2000/svg',svg=document.createElementNS(space,'svg'),path=document.createElementNS(space,'path');
    svg.setAttribute('viewBox','0 0 24 24');path.setAttribute('d',ICONS[name]);
    if(SOLID.includes(name))svg.setAttribute('class','solid');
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
  const looped=new WeakSet,isPicture=v=>v.loop&&!looped.has(v)&&(v.muted||!v.volume);
  const videos=()=>{
    for(const v of known)if(!v.isConnected&&v!==shown)known.delete(v);
    return [...known].filter(v=>usable(v)&&!isPicture(v)).sort((a,b)=>a.paused-b.paused||area(b)-area(a));
  };
  // Large enough to be watched, even when it is scrolled away.
  const isShown=v=>{const r=v.getBoundingClientRect();return r.width>=200&&r.height>=110&&v.checkVisibility({visibilityProperty:true})};
  let offeredOnce=false;
  const note=v=>{
    if(!(v instanceof HTMLVideoElement)||known.has(v))return;
    known.add(v);
    const seen=()=>{
      if(!T.offer||!usable(v)||isPicture(v)||!isShown(v))return;
      told=null;watch();
      // Once, and only for the main video of a page: in a feed it would never stop.
      if(replacing){if(v!==shown)take(v)}
      else if(!offeredOnce&&!isPreview(v)&&!shown&&!document.fullscreenElement&&area(v)>=innerWidth*innerHeight/5){offeredOnce=true;show(v,6000)}
    };
    v.addEventListener('playing',seen);
    if(!v.paused)seen();
  };
  for(const name of ['play','playing'])addEventListener(name,e=>note(e.composedPath()[0]),true);
  // Lys shows a button in its address bar. Only the page can talk to Lys, so each frame tells the one around it.
  const SEEN='lys-player-seen',GONE='lys-player-gone',leads=new Set;
  let told=false,watching=0;
  const tell=on=>{
    if(told===on)return;
    told=on;
    if(self===top)self.chrome?.webview?.postMessage('nav-video'+(on?1:0));else parent.postMessage(on?SEEN:GONE,'*');
  };
  // Many sites go on to another page without a load, and keep their video out of sight.
  const watch=()=>{
    for(const w of leads)if(w.closed)leads.delete(w);
    tell(!!shown||leads.size>0||videos().some(isShown));
    // Lys asks the user once, for a video that they chose to watch.
    if(!asked&&!replacing&&known.size&&videos().some(v=>canReplace(v)&&!v.paused&&(!v.muted&&v.volume||navigator.userActivation?.hasBeenActive)))wish();
    if(replacing&&!shown&&known.size)take();
    if(!watching)watching=setInterval(()=>{watch();if(!known.size&&!leads.size){clearInterval(watching);watching=0}},2000);
  };
  // The player in the place of the one of the site, once the user allows it. Lys tells the page, which tells its frames.
  const WISH='lys-player-wish',ON='lys-player-on',OFF='lys-player-off',left=new WeakMap;
  let replacing=false,asked=false;
  const wish=()=>{asked=true;if(self===top)self.chrome?.webview?.postMessage('nav-replace');else parent.postMessage(WISH,'*')};
  // A preview over a title, or the trailer behind the first one of a page: short, and without what a player has. Taken
  // later if the user turns its sound on and it has a bar.
  const isPreview=v=>{
    if(v.closest('a[href],[role=link]'))return true;
    if(!(v.duration<300)||v.controls)return false;
    if(v.muted||!v.volume)return true;
    if(v.closest(PLAYERS)||self!==top&&area(v)>innerWidth*innerHeight*.6)return false;
    const r=v.getBoundingClientRect(),bar=e=>{const x=e.getBoundingClientRect();return x.width>r.width*.4&&x.left>=r.left-20&&x.right<=r.right+20&&x.top>=r.top&&x.bottom<=r.bottom+80};
    return !around(v,'[role=slider],input[type=range],[class*=seek i],[class*=progress i],[class*=scrub i]',bar).length;
  };
  const canReplace=v=>{
    const r=v.getBoundingClientRect();
    return usable(v)&&!isPicture(v)&&(v===shown||!isPreview(v))&&r.width>=300&&r.height>=160&&isShown(v)&&(!v.paused||v.currentTime>0)&&(left.get(v)||0)<4;
  };
  const take=(v=videos().filter(canReplace)[0])=>{
    if(!v||v===shown||!canReplace(v)||shown&&(!isInline||!shown.paused&&!shown.ended&&isShown(shown))||document.fullscreenElement&&!document.fullscreenElement.contains(v))return;
    open(v,true);
  };
  const replace=on=>{
    replacing=on;
    if(on)take();else if(shown&&isInline)close();
    for(const f of document.querySelectorAll('iframe'))f.contentWindow?.postMessage(on?ON:OFF,'*');
    for(const w of leads)w.postMessage(on?ON:OFF,'*');
  };
  addEventListener('lys-player-replace',e=>replace(!!e.detail));
  addEventListener('message',e=>{
    if(e.data===WISH&&e.source&&e.source!==self){
      e.stopImmediatePropagation();
      if(replacing)e.source.postMessage(ON,'*');else if(T.offer&&!asked)wish();
    }else if((e.data===ON||e.data===OFF)&&self!==top&&e.source===parent){
      e.stopImmediatePropagation();
      if(replacing!==(e.data===ON))replace(e.data===ON);
    }
  });
  addEventListener('message',e=>{
    if(e.data!==SEEN&&e.data!==GONE||!e.source||e.source===self)return;
    e.stopImmediatePropagation();
    leads.delete(e.source);
    if(e.data===SEEN){leads.add(e.source);told=null;if(replacing)e.source.postMessage(ON,'*')}
    if(T.offer)watch();
  });
  addEventListener('pagehide',()=>{if(self!==top&&told)tell(false)});
  addEventListener('pageshow',e=>{if(e.persisted&&(known.size||leads.size)&&T.offer){told=null;watch()}});
  const play=proto.play;
  proto.play=new Proxy(play,{apply(f,v,args){note(v);return Reflect.apply(f,v,args)}});

  // The button that shows over a video while the mouse is on it.
  let offer=null,offered=null,shown=null,isInline=false,timer=0;
  const hide=()=>{clearTimeout(timer);offer?.host.remove();offered=null};
  const show=(v,time=2500)=>{
    if(!offer){
      offer=box();
      offer.button=key('video',T.video_player,()=>{const v=offered;hide();if(v)if(T.touch&&document.fullscreenEnabled){open(v,false,true);full(v)}else open(v)},'offer');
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
  // A finger only shows it by touching the video.
  addEventListener(T.touch?'pointerdown':'pointermove',e=>{
    if(!T.offer||!e.isTrusted||e.pointerType==='touch'&&!T.touch||shown||replacing||!known.size||e.timeStamp-last<80)return;
    last=e.timeStamp;
    const on=v=>{const r=place(v);return (!v.paused||v.currentTime>0)&&r.right-r.left>=300&&r.bottom-r.top>=160&&e.clientX>=r.left&&e.clientX<=r.right&&e.clientY>=r.top&&e.clientY<=r.bottom};
    const v=document.fullscreenElement?null:videos().find(on);
    if(v)show(v,T.touch?4000:2500);else if(offered&&!e.composedPath().includes(offer?.host))hide();
  },{capture:true,passive:true});
  addEventListener('scroll',()=>offered&&hide(),{capture:true,passive:true});

  // Quality. Only the player of the site can change it, so each of the usual ones is asked in its own way. The answer
  // holds the choices, the one in use, and how to change it. `null` stands for the automatic choice.
  const streams=new WeakMap;
  // hls.js does not say which video it feeds, so it is noted when it takes one.
  const followHls=H=>{
    const p=H?.prototype,attach=p?.attachMedia;
    if(typeof attach!=='function'||p[ONCE])return;
    Object.defineProperty(p,ONCE,{value:true});
    p.attachMedia=function(x){const v=x?.media||x;if(v instanceof HTMLMediaElement)streams.set(v,this);return Reflect.apply(attach,this,arguments)};
  };
  try{
    let H=self.Hls;
    followHls(H);
    Object.defineProperty(self,'Hls',{configurable:true,enumerable:true,get:()=>H,set:x=>{H=x;try{followHls(x)}catch{}}});
    let S=self.shaka;
    followShaka(S);
    Object.defineProperty(self,'shaka',{configurable:true,enumerable:true,get:()=>{try{followShaka(S)}catch{}return S},set:x=>{S=x;try{followShaka(x)}catch{}}});
  }catch{}
  // Shaka does not say it either.
  const shakas=new WeakMap;
  const followShaka=S=>{
    const p=S?.Player?.prototype,attach=p?.attach;
    if(typeof attach!=='function'||p[ONCE])return;
    Object.defineProperty(p,ONCE,{value:true});
    p.attach=function(v){if(v instanceof HTMLMediaElement)shakas.set(v,this);return Reflect.apply(attach,this,arguments)};
  };
  const ofShaka=v=>{try{return v.ui?.getControls?.()?.getPlayer?.()}catch{}};
  // A film is often cut above and below: 1920 by 800 is still called 1080p.
  const nameOf=(w,h)=>{
    if(!h)return '';
    const n=w>h?Math.max(h,Math.round(w*9/16)):h,usual=[144,240,360,480,540,720,1080,1440,2160,4320].find(x=>Math.abs(x-n)<=x*.04);
    return (usual||n)+'p';
  };
  const QUALITIES=[
    v=>{
      const p=v.closest('.html5-video-player');
      if(typeof p?.getAvailableQualityLevels!=='function'||typeof p.setPlaybackQualityRange!=='function')return;
      const names={highres:'4320p',hd2880:'2880p',hd2160:'2160p',hd1440:'1440p',hd1080:'1080p',hd720:'720p',large:'480p',medium:'360p',small:'240p',tiny:'144p'};
      const list=p.getAvailableQualityLevels().filter(x=>names[x]).map(x=>({id:x,name:names[x]}));
      const now=p.getPreferredQuality?.();
      return {list,now:names[now]?now:null,set:x=>p.setPlaybackQualityRange(x||'auto',x||'auto')};
    },
    v=>{
      const h=streams.get(v);
      if(!h?.levels?.length)return;
      const list=h.levels.map((x,i)=>({id:i,name:nameOf(x.width,x.height)||x.name||Math.round(x.bitrate/1000)+' kb/s',rate:x.bitrate}));
      return {list,now:h.autoLevelEnabled?null:h.loadLevel,set:x=>h.nextLevel=x??-1};
    },
    v=>{
      if(typeof self.jwplayer!=='function')return;
      for(let i=0;i<8;i++){
        const p=self.jwplayer(i);
        if(typeof p?.getQualityLevels!=='function')return;
        if(!p.getContainer?.()?.contains(v))continue;
        const all=(p.getQualityLevels()||[]).map((x,i)=>({id:i,name:x.label||nameOf(x.width,x.height),auto:/^auto/i.test(x.label)}));
        const auto=all.find(x=>x.auto),now=p.getCurrentQuality();
        return {list:all.filter(x=>!x.auto),now:auto&&now===auto.id?null:now,fixed:!auto,set:x=>p.setCurrentQuality(x??auto.id)};
      }
    },
    v=>{
      const p=Object.values(self.videojs?.getPlayers?.()||{}).find(p=>p?.el?.()?.contains(v)),tech=p?.tech?.(true);
      const all=(tech?.vhs||tech?.hls)?.representations?.();
      if(!all?.length)return;
      const on=all.filter(x=>x.enabled()),list=all.map(x=>({id:x.id,name:nameOf(x.width,x.height)||Math.round(x.bandwidth/1000)+' kb/s',rate:x.bandwidth}));
      return {list,now:on.length===1&&all.length>1?on[0].id:null,set:id=>{
        // In one step: each call starts a change of its own, and they get in the way of each other.
        const wanted=all.filter(x=>id===null||x.id===id),last=wanted.pop();
        for(const x of all)if(x.playlist)x.playlist.disabled=x===last||!wanted.includes(x);else if(x!==last)x.enabled(wanted.includes(x));
        last.enabled(true);
      }};
    },
    // Several files for the same video.
    v=>{
      const all=[...v.querySelectorAll('source[src]')].filter(x=>v.canPlayType(x.type||'video/mp4'));
      const list=all.map(x=>({id:x.src,name:(x.getAttribute('size')||x.getAttribute('res')||x.getAttribute('label')||'').replace(/^(\d{3,4})$/,'$1p')})).filter(x=>x.name);
      if(list.length<2)return;
      return {list,now:v.currentSrc,fixed:true,set:src=>{
        const {currentTime,paused,playbackRate}=v;
        v.src=src;
        v.addEventListener('loadedmetadata',()=>{v.currentTime=currentTime;v.playbackRate=playbackRate;if(!paused)play.call(v).catch(()=>{})},{once:true});
      }};
    },
  ];
  const qualityOf=v=>{
    for(const ask of QUALITIES){
      let q;
      try{q=ask(v)}catch{}
      if(!q?.list.length)continue;
      // One line for each name, with the best that it has.
      const best=new Map;
      for(const x of q.list){const y=best.get(x.name);if(!y||x.id===q.now||y.id!==q.now&&(x.rate||0)>(y.rate||0))best.set(x.name,x)}
      q.list=[...best.values()].sort((a,b)=>parseInt(b.name)-parseInt(a.name)||0);
      return q;
    }
  };

  // Languages of the sound, and subtitles. As for the quality, the player of each site is asked in its own way. Each part
  // holds the choices, the one in use, and how to change it. `null` stands for no subtitles.
  const netflixOf=()=>{
    const all=self.netflix?.appContext?.state?.playerApp?.getAPI?.()?.videoPlayer,ids=all?.getAllPlayerSessionIds?.()||[];
    // The others are the trailers of the page.
    const id=ids.find(x=>String(x).startsWith('watch'))??ids[0];
    return id===undefined?null:all.getVideoPlayerBySessionId(id);
  };
  const LANGUAGES=[
    ()=>{
      const p=netflixOf(),line=x=>({id:x.trackId,name:x.displayName});
      if(!p)return;
      const spoken=p.getAudioTrackList?.()||[],written=p.getTimedTextTrackList?.()||[],now=p.getTimedTextTrack?.();
      return {
        sound:{list:spoken.map(line),now:p.getAudioTrack?.()?.trackId,set:id=>p.setAudioTrack(spoken.find(x=>x.trackId===id))},
        words:{list:written.filter(x=>!x.isNoneTrack).map(line),now:!now||now.isNoneTrack?null:now.trackId,
          set:id=>p.setTimedTextTrack(written.find(x=>id===null?x.isNoneTrack:x.trackId===id))},
      };
    },
    v=>{
      const p=v.closest('.html5-video-player');
      if(typeof p?.getPlayerResponse!=='function')return;
      const info=x=>x?.getLanguageInfo?.(),spoken=(p.getAvailableAudioTracks?.()||[]).filter(info);
      const written=p.getPlayerResponse()?.captions?.playerCaptionsTracklistRenderer?.captionTracks||[],now=p.getOption?.('captions','track');
      const used=written.find(x=>x.languageCode===now?.languageCode&&(x.kind||'')===(now.kind||''));
      return {
        sound:{list:spoken.map(x=>({id:info(x).id,name:info(x).name})),now:info(p.getAudioTrack?.())?.id,set:id=>p.setAudioTrack(spoken.find(x=>info(x).id===id))},
        words:{list:written.map(x=>({id:x.vssId,name:x.name?.simpleText||x.name?.runs?.map(r=>r.text).join('')||x.languageCode})),now:used?.vssId??null,set:id=>{
          const x=written.find(x=>x.vssId===id);
          p.loadModule?.('captions');
          p.setOption('captions','track',x?{languageCode:x.languageCode,kind:x.kind,vss_id:x.vssId}:{});
        }},
      };
    },
    v=>{
      const h=streams.get(v),line=(x,i)=>({id:i,name:x.name||nameOfLanguage(x.lang)});
      if(!h?.levels)return;
      return {
        sound:{list:(h.audioTracks||[]).map(line),now:h.audioTrack,set:i=>h.audioTrack=i},
        words:{list:(h.subtitleTracks||[]).map(line),now:h.subtitleTrack>=0?h.subtitleTrack:null,set:i=>{h.subtitleDisplay=i!==null;h.subtitleTrack=i??-1}},
      };
    },
    v=>{
      const p=shakas.get(v)||ofShaka(v);
      if(typeof p?.getVariantTracks!=='function')return;
      const spoken=p.getVariantTracks(),written=p.getTextTracks?.()||[],used=written.find(x=>x.active);
      const line=x=>({id:x.language,name:nameOfLanguage(x.language)});
      return {
        sound:{list:spoken.map(line),now:spoken.find(x=>x.active)?.language,set:id=>p.selectAudioLanguage(id)},
        words:{list:written.map(x=>({id:x.id,name:x.label||nameOfLanguage(x.language)})),now:used&&p.isTextTrackVisible?.()!==false?used.id:null,
          set:id=>{if(id!==null)p.selectTextTrack(written.find(x=>x.id===id));p.setTextTrackVisibility(id!==null)}},
      };
    },
    v=>{
      if(typeof self.jwplayer!=='function')return;
      for(let i=0;i<8;i++){
        const p=self.jwplayer(i);
        if(typeof p?.getAudioTracks!=='function')return;
        if(!p.getContainer?.()?.contains(v))continue;
        // The first of the subtitles stands for none.
        return {
          sound:{list:(p.getAudioTracks()||[]).map((x,i)=>({id:i,name:x.name||nameOfLanguage(x.language)})),now:p.getCurrentAudioTrack(),set:i=>p.setCurrentAudioTrack(i)},
          words:{list:(p.getCaptionsList()||[]).map((x,i)=>({id:i,name:x.label})).slice(1),now:p.getCurrentCaptions()||null,set:i=>p.setCurrentCaptions(i??0)},
        };
      }
    },
    // The tracks of video.js, or else those of the engine.
    v=>{
      const p=Object.values(self.videojs?.getPlayers?.()||{}).find(p=>p?.el?.()?.contains(v));
      const spoken=[...p?.audioTracks?.()||v.audioTracks||[]],written=[...p?.textTracks?.()||v.textTracks].filter(x=>/^(subtitles|captions)$/.test(x.kind));
      const line=(x,i)=>({id:i,name:x.label||nameOfLanguage(x.language)}),at=(all,f)=>{const i=all.findIndex(f);return i<0?null:i};
      return {
        sound:{list:spoken.map(line),now:at(spoken,x=>x.enabled),set:i=>{spoken[i].enabled=true;spoken.forEach((x,j)=>{if(j!==i)x.enabled=false})}},
        words:{list:written.map(line),now:at(written,x=>x.mode==='showing'),set:i=>written.forEach((x,j)=>x.mode=j===i?'showing':'disabled')},
      };
    },
  ];
  const nameOfLanguage=code=>{
    try{const s=new Intl.DisplayNames([document.documentElement.lang||navigator.language,navigator.language],{type:'language'}).of(code);return s[0].toUpperCase()+s.slice(1)}catch{return code||'?'}
  };
  // Other sites, such as Prime Video, only have their own menu: its lines are read, then pressed.
  const SOUNDS=/audio|langu|sprache|idioma|lingua|język|язык|озвуч|لغة|音声|言語|오디오|언어|音频|语言|音轨/i;
  const WORDS=/subtitle|caption|timed-?text|sous-titre|untertitel|subt[ií]t|sottotit|legenda|napis|субтитр|altyaz|ترجم|字幕|자막/i;
  const deep=(names,root=document,found=[])=>{
    for(const e of root.querySelectorAll('*')){if(e.localName==='lys-player')continue;if(e.matches(names))found.push(e);if(e.shadowRoot)deep(names,e.shadowRoot,found)}
    return found;
  };
  const marks=e=>['id','name','class','aria-label','data-testid','data-uia','title'].map(x=>e.getAttribute(x)||'').join(' ');
  // Over the video, or not drawn at all.
  const isOver=(v,e)=>{
    const a=v.getBoundingClientRect(),b=e.getBoundingClientRect();
    return !b.width||b.right>a.left&&b.left<a.right&&b.bottom>a.top&&b.top<a.bottom+80;
  };
  const kindOf=e=>{
    // The line itself only tells the language, but for the name of its group.
    let text=e.getAttribute('name')||'';
    for(let i=0;e&&i<8;i++){
      const sound=SOUNDS.test(text),words=WORDS.test(text);
      if(sound!==words)return sound?'sound':'words';
      if(sound)return;
      e=e.parentElement||e.getRootNode().host;
      if(!e||e===document.body)return;
      const head=e.querySelector(':scope>:is(h1,h2,h3,h4,h5,legend,header,[class*=title i],[class*=header i])');
      text=marks(e)+' '+(head&&!head.querySelector('input,[role]')?head.textContent:'');
    }
  };
  const linesOf=v=>{
    const all={sound:[],words:[]};
    for(const e of deep('input[type=radio],[role=radio],[role=menuitemradio]')){
      const kind=isOver(v,e)&&kindOf(e);
      if(!kind)continue;
      const name=((e.labels?.[0]||e.closest('label')||e).textContent.trim()||e.getAttribute('aria-label')||'').replace(/\s+/g,' ').slice(0,60);
      if(name&&!all[kind].some(x=>x.name===name))all[kind].push({name,e,on:e.checked||e.getAttribute('aria-checked')==='true'});
    }
    return all;
  };
  const wait=ms=>new Promise(r=>setTimeout(r,ms));
  // Opens the menu of the site if it has to, and closes it after. A button without a menu is pressed back.
  const inMenu=async(v,use)=>{
    const has=x=>x.sound.length||x.words.length;
    let all=linesOf(v);
    if(has(all))return use(all);
    const fits=e=>{
      const text=marks(e);
      return (SOUNDS.test(text)||WORDS.test(text))&&!/mute|volume/i.test(text)&&!e.hasAttribute('aria-pressed')&&!e.hasAttribute('href')&&e.getBoundingClientRect().width>0&&isOver(v,e);
    };
    for(const e of deep('button,[role=button]').filter(fits).slice(0,3)){
      e.click();
      for(let i=0;i<8&&!has(all);i++){await wait(100);all=linesOf(v)}
      const done=has(all)&&use(all);
      if(done)await wait(100);
      if(e.isConnected&&(!done||has(linesOf(v))))e.click();
      if(done)return done;
    }
  };
  const languagesOf=async v=>{
    const found={};
    for(const ask of LANGUAGES){
      let x;
      try{x=ask(v)}catch{}
      for(const k of ['sound','words']){
        const part=x?.[k];
        if(found[k]||!part?.list.length)continue;
        const names=new Set;
        found[k]={...part,none:k==='words',list:part.list.filter(y=>y.name&&(y.id===part.now||!part.list.some(z=>z.id===part.now&&z.name===y.name))&&!names.has(y.name)&&names.add(y.name))};
      }
    }
    if(found.sound)return found;
    await inMenu(v,all=>{
      for(const k of ['sound','words']){
        if(found[k]||!all[k].length)continue;
        const list=all[k].map(x=>({id:x.name,name:x.name}));
        // It has a line of its own for no subtitles.
        found[k]={list,none:false,now:all[k].find(x=>x.on)?.name,set:name=>inMenu(v,all=>{const x=all[k].find(x=>x.name===name);x?.e.click();return !!x}).then(ok=>{if(!ok)throw 0})};
      }
      return true;
    });
    return found;
  };

  // Subtitles that the site draws over its video, in the usual players. They are copied into this one.
  // What passes an advert. Only a real click counts there, so the button itself is brought to the front.
  const SKIP='.ytp-skip-ad-button,.ytp-ad-skip-button-modern,.ytp-ad-skip-button,.jw-skip,.vast-skip-button,.vjs-skip-ad,.skip-ad-button,.skip_button';
  // The nearest of these around the video.
  const around=(v,names,fits)=>{
    for(let e=v.parentElement,i=0;e&&i<8&&e!==document.body;e=e.parentElement,i++){
      const found=[...e.querySelectorAll(names)].filter(fits);
      if(found.length)return found;
    }
    return [];
  };
  const isDrawn=e=>e.checkVisibility({visibilityProperty:true,opacityProperty:true});
  const textOf=e=>(e.innerText||'').split('\n').map(x=>x.trim()).filter(Boolean).join('\n');
  // `all`: also those that the engine shows itself.
  const subtitlesOf=(v,all)=>{
    const site=around(v,CAPTIONS,e=>isDrawn(e)&&textOf(e)).map(textOf);
    if(site.length)return site.join('\n').slice(0,600);
    // A player of its own: it reads a hidden track, and writes the same words over the video.
    const plain=x=>x.replace(/<[^>]*>/g,'').replace(/\s+/g,' ').trim();
    for(const t of v.textTracks){
      if(t.mode==='disabled'||t.mode==='showing'&&!all||!/^(subtitles|captions)$/.test(t.kind)||!t.activeCues?.length)continue;
      const text=[...t.activeCues].map(c=>(c.text||'').replace(/<[^>]*>/g,'').trim()).join('\n');
      if(!text)continue;
      if(t.mode==='showing')return text.slice(0,600);
      for(let e=v.parentElement,i=0;e&&i<5&&e!==document.body;e=e.parentElement,i++)if(plain(e.textContent||'').includes(plain(text)))return text.slice(0,600);
    }
    return '';
  };

  // Where the player of the site is: its usual names, or all that has the size of the video.
  const PLAYERS='.html5-video-player,.jwplayer,.video-js,.plyr,.shaka-video-container,.art-video-player,.dplayer,.fp-player,.flowplayer,.mejs__container,media-player,mux-player,[data-media-player]';
  const near=(a,b)=>Math.abs(a-b)<=Math.max(4,b*.03);
  const placeOf=v=>{
    const r=v.getBoundingClientRect(),usual=v.parentElement?.closest(PLAYERS),u=usual?.getBoundingClientRect();
    // The video can be larger than its player, which cuts it.
    if(u&&u.width>=r.width/2&&u.height>=r.height/2&&u.width<=r.width*3&&u.height<=r.height*3)return usual;
    let best=null;
    for(let e=v.parentElement;e&&e!==document.body&&e!==document.documentElement;e=e.parentElement){
      const x=e.getBoundingClientRect();
      if(near(x.width,r.width)&&near(x.height,r.height))best=e;
      // Some boxes have no height of their own.
      else if(x.width&&x.height)break;
    }
    return best;
  };
  // An advert has its own buttons, so the player of the site comes back for as long as it lasts.
  const isAdvert=(v,place)=>{
    if(v.closest('.ad-showing,.ad-interrupting,.jw-flag-ads,.vjs-ad-playing')||around(v,SKIP,e=>e.checkVisibility({opacityProperty:true})&&e.offsetWidth>0).length)return true;
    const r=v.getBoundingClientRect(),all=place?place.querySelectorAll('iframe,video'):[];
    return [...all].some(e=>{
      if(e===v||!e.checkVisibility({opacityProperty:true})||e.tagName==='VIDEO'&&e.paused)return false;
      const x=e.getBoundingClientRect();
      return x.width*x.height>r.width*r.height/2;
    });
  };

  // Anime4K, which makes drawn videos sharper with the graphics card. The programs come from Lys when they are first asked
  // for, as steps to replay (assets/anime4k). Each picture of the video goes through them to a canvas over it.
  const ANIME='lys-player-anime',MODES=['fast','a','b','c'],graphs=new Map,waiting=[];
  let animeMode,applyAnime=()=>{};
  // An empty mode asks for the one that the user chose here before. Any other is a new choice.
  const askAnime=(mode,from=null)=>{waiting.push(from);if(self===top)self.chrome?.webview?.postMessage('nav-anime'+mode);else parent.postMessage(ANIME+mode,'*')};
  const gotAnime=x=>{
    if(!x||typeof x.mode!=='string')return;
    if(x.graph)graphs.set(x.mode,x.graph);
    // The answers come in the order of the questions.
    const from=waiting.shift();
    if(from)from.postMessage({[ANIME]:x},'*');
    else if(from===null){animeMode=x.mode;applyAnime()}
  };
  addEventListener(ANIME,e=>gotAnime(e.detail));
  addEventListener('message',e=>{
    if(self!==top&&e.source===parent&&e.data?.[ANIME]){e.stopImmediatePropagation();gotAnime(e.data[ANIME])}
    else if(typeof e.data==='string'&&e.data.startsWith(ANIME)&&e.source&&e.source!==self){
      e.stopImmediatePropagation();
      const mode=e.data.slice(ANIME.length);
      if(!mode||mode==='off'||MODES.includes(mode))askAnime(mode,e.source);
    }
  });
  // The settings of the player, which Lys keeps for all sites. Each frame asks the one around it, as above.
  const LOOK='lys-player-look',PICTURES={fit:'contain',crop:'cover',stretch:'fill'},askers=new Set;
  const prefs={jump:10,keep_speed:false,speed:1,picture:'fit',words_size:100,words_box:true,time_left:false};
  let isLookKnown=false,applyLook=()=>{};
  const askLook=(change=null)=>{if(self===top)self.chrome?.webview?.postMessage('nav-look'+(change?JSON.stringify(change):''));else parent.postMessage({[LOOK]:{change}},'*')};
  const gotLook=x=>{
    if(!x||typeof x!=='object')return;
    for(const k in prefs)if(typeof x[k]===typeof prefs[k]&&(k!=='picture'||Object.hasOwn(PICTURES,x[k])))prefs[k]=x[k];
    isLookKnown=true;
    for(const w of askers)if(w.closed)askers.delete(w);else w.postMessage({[LOOK]:{now:{...prefs}}},'*');
    applyLook();
  };
  const setLook=change=>{Object.assign(prefs,change);applyLook();askLook(change)};
  addEventListener(LOOK,e=>gotLook(e.detail));
  addEventListener('message',e=>{
    const x=e.data?.[LOOK];
    if(!x||!e.source||e.source===self)return;
    e.stopImmediatePropagation();
    if(x.now){if(self!==top&&e.source===parent)gotLook(x.now)}
    else{askers.add(e.source);askLook(x.change)}
  });
  let gpu=null,cardName='';
  // The programs of a mode once they are ready for the card, and its textures for a moment after the player closes: it opens
  // again right away to fill the screen, and making them anew would hold up all that shows.
  const ready=new WeakMap;
  let kept=null;
  const drop=()=>{if(!kept)return;clearTimeout(kept.timer);for(const t of kept.textures)t.destroy();kept=null};
  const getGpu=()=>gpu||=(async()=>{
    const adapter=await navigator.gpu?.requestAdapter({powerPreference:'high-performance'});
    if(!adapter)throw Error('no adapter');
    const limits=Object.fromEntries(['maxBufferSize','maxStorageBufferBindingSize','maxTextureDimension2D'].map(k=>[k,adapter.limits[k]]));
    const device=await adapter.requestDevice({requiredLimits:limits});
    device.lost.then(()=>gpu=null);
    cardName=[adapter.info?.vendor,adapter.info?.architecture].filter(Boolean).join(' ');
    return device;
  })().catch(e=>{gpu=null;throw e});
  // Shows a texture on the canvas.
  const SHOW=`@group(0) @binding(0) var s:sampler;@group(0) @binding(1) var t:texture_2d<f32>;struct O{@builtin(position) p:vec4f,@location(0) u:vec2f}
    @vertex fn v(@builtin(vertex_index) i:u32)->O{let u=vec2f(f32((i<<1)&2),f32(i&2));return O(vec4f(u.x*2-1,1-u.y*2,0,1),u);}
    @fragment fn f(o:O)->@location(0) vec4f{return textureSampleBaseClampToEdge(t,s,o.u);}`;
  // `fail` gets `slow`, `protected`, or nothing when this video cannot be read: a site may forbid it.
  const animate=(v,graph,canvas,fail)=>{
    const between=new OffscreenCanvas(1,1).getContext('2d',{alpha:false});
    let over=false,frame=0,busy=0,missed=false,width=0,height=0,textures=[],draw=null,card=null,errors=0,last=performance.now(),seen=0,late=0,since=0,poor=0;
    const stop=new AbortController,on=(name,f)=>v.addEventListener(name,f,{signal:stop.signal});
    const cover=on=>{canvas.classList.toggle('off',!on);v.toggleAttribute(DRAWN,on)},veil=()=>cover(false);
    veil();
    const end=()=>{
      if(over)return;
      over=true;stop.abort();veil();
      v.cancelVideoFrameCallback(frame);
      drop();
      if(textures.length)kept={textures,graph,width,height,device:card,timer:setTimeout(drop,3000)};
      textures=[];
      try{canvas.getContext('webgpu')?.unconfigure()}catch{}
    };
    const quit=why=>{if(!over){end();fail(why)}};
    (async()=>{
      const device=card=await getGpu();
      if(over)return;
      device.lost.then(()=>quit());
      device.addEventListener('uncapturederror',()=>quit(),{signal:stop.signal});
      const prepare=async()=>{
        const module=code=>device.createShaderModule({code}),layouts=graph.layouts.map(entries=>device.createBindGroupLayout({entries}));
        const layoutOf=p=>device.createPipelineLayout({bindGroupLayouts:[layouts[p.layout]]});
        const pipelines=await Promise.all(graph.passes.map(p=>{
          const x=graph.programs[p.program];
          return x.compute?device.createComputePipelineAsync({layout:layoutOf(p),compute:{module:module(x.compute[0]),entryPoint:x.compute[1]}})
            :device.createRenderPipelineAsync({layout:layoutOf(p),vertex:{module:module(x.vertex[0]),entryPoint:x.vertex[1]},fragment:{module:module(x.fragment[0]),entryPoint:x.fragment[1],targets:[{format:x.format}]}});
        }));
        const format=navigator.gpu.getPreferredCanvasFormat(),show=module(SHOW),sampler=device.createSampler({magFilter:'linear',minFilter:'linear'});
        const shower=await device.createRenderPipelineAsync({layout:'auto',vertex:{module:show,entryPoint:'v'},fragment:{module:show,entryPoint:'f',targets:[{format}]}});
        return {device,layouts,pipelines,format,sampler,shower};
      };
      if(ready.get(graph)?.device!==device){const x=prepare();x.device=device;x.catch(()=>ready.delete(graph));ready.set(graph,x)}
      const {layouts,pipelines,format,sampler,shower}=await ready.get(graph);
      if(over)return;
      const context=canvas.getContext('webgpu');
      context.configure({device,format,alphaMode:'opaque'});
      const color=view=>({colorAttachments:[{view,loadOp:'clear',storeOp:'store'}]});
      // The size changes with the quality of a stream.
      const build=()=>{
        for(const t of textures)t.destroy();
        [width,height]=[v.videoWidth,v.videoHeight];
        // The picture of the video is copied to the first one.
        if(kept?.graph===graph&&kept.device===device&&kept.width===width&&kept.height===height){textures=kept.textures;clearTimeout(kept.timer);kept=null}
        else textures=graph.textures.map(([scale,format,usage],i)=>device.createTexture({size:[width*scale,height*scale],format,usage:i?usage:usage|GPUTextureUsage.COPY_DST}));
        const views=textures.map(t=>t.createView());
        const groups=graph.passes.map(p=>device.createBindGroup({layout:layouts[p.layout],entries:p.group.map(([binding,i])=>({binding,resource:i<0?sampler:views[i]}))}));
        const showing=device.createBindGroup({layout:shower.getBindGroupLayout(0),entries:[{binding:0,resource:sampler},{binding:1,resource:views[graph.output]}]});
        draw=()=>{
          // Through a canvas: straight from the video, the colors of some change, and some cards refuse it.
          if(between.canvas.width!==width||between.canvas.height!==height){between.canvas.width=width;between.canvas.height=height}
          between.drawImage(v,0,0,width,height);
          device.queue.copyExternalImageToTexture({source:between.canvas},{texture:textures[0]},[width,height]);
          // Not larger than it shows: a picture of 4K weighs on the whole screen.
          const full=textures[graph.output],fits=/cover|fill|none/.test(canvas.style.objectFit)?Math.max:Math.min;
          const part=Math.min(1,canvas.clientWidth?fits(canvas.clientWidth/full.width,canvas.clientHeight/full.height)*devicePixelRatio:1);
          const w=Math.ceil(full.width*part),h=Math.ceil(full.height*part);
          if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}
          let encoder=device.createCommandEncoder();
          graph.passes.forEach((p,i)=>{
            // In small parts, between which the card can draw the rest of the screen, as the mouse.
            if(i&&i%4===0){device.queue.submit([encoder.finish()]);encoder=device.createCommandEncoder()}
            const pass=p.target===undefined?encoder.beginComputePass():encoder.beginRenderPass(color(views[p.target]));
            pass.setPipeline(pipelines[i]);pass.setBindGroup(0,groups[i]);
            if(p.target===undefined)pass.dispatchWorkgroups(Math.ceil(width*p.scale/8),Math.ceil(height*p.scale/8));else pass.draw(6);
            pass.end();
          });
          const pass=encoder.beginRenderPass(color(context.getCurrentTexture().createView()));
          pass.setPipeline(shower);pass.setBindGroup(0,showing);pass.draw(3);pass.end();
          device.queue.submit([encoder.finish()]);
        };
      };
      const arm=()=>{if(!over){v.cancelVideoFrameCallback(frame);frame=v.requestVideoFrameCallback(step)}};
      const step=()=>{
        if(over)return;
        arm();
        last=performance.now();
        // Its pictures would all be black, without an error. The keys can come after the start.
        if(v.mediaKeys)return quit('protected');
        if(!v.videoWidth||v.readyState<2)return;
        // More than this has no use for it, and would ask too much of the card.
        if(v.videoWidth>1920||v.videoHeight>1200)return quit();
        // The card is slow when it leaves out most of the pictures, for a while. How late each one comes says nothing: a fast
        // card answers late too, when it saves power or first gets the programs.
        if(last-since>3000){
          poor=seen>9&&late>seen*.6?poor+1:0;
          if(poor>2)return quit('slow');
          seen=late=0;since=last;
        }
        seen++;
        if(busy>1){missed=true;late++;return}
        try{
          if(v.videoWidth!==width||v.videoHeight!==height)build();
          draw();errors=0;
        }catch(e){
          if(e.name==='SecurityError'||++errors>5)quit();
          return;
        }
        busy++;missed=false;
        device.queue.onSubmittedWorkDone().then(()=>{
          busy--;
          if(over||v.seeking)return;
          cover(true);
          // Once paused, no other picture comes to replace a late one.
          if(missed&&v.paused)step();
        },()=>quit());
      };
      // The last picture may not have been told of yet.
      on('pause',step);
      on('seeking',veil);on('emptied',veil);
      for(const name of ['seeked','playing','loadeddata'])on(name,arm);
      // The engine sometimes forgets to tell of the next picture after a jump.
      on('timeupdate',()=>{if(!v.paused&&!v.seeking&&performance.now()-last>600){veil();last=performance.now();arm()}});
      step();
    })().catch(()=>quit());
    return end;
  };

  // Player
  const clock=s=>{
    if(!Number.isFinite(s))s=0;
    s=Math.floor(s);
    const two=n=>String(n).padStart(2,'0'),h=Math.floor(s/3600),m=Math.floor(s/60)%60;
    return h?`${h}:${two(m)}:${two(s%60)}`:`${m}:${two(s%60)}`;
  };
  let close=()=>{};
  // The next opening fades in: the site went on to another video, or the user asked for the next one.
  let carry=false;
  // Gives the keyboard to the player, here or in the frame that holds it.
  let takeKeys=()=>{};
  // A frame that may not use the full screen asks the page around it, whose frame then fills it.
  let askFull=null;
  const canFull=()=>document.fullscreenEnabled||!!askFull;
  const full=(v=shown)=>{
    if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});
    else if(document.fullscreenEnabled){
      // A phone turns for a film, and not for a video that is taller than it is wide.
      if(T.touch&&self===top)self.chrome?.webview?.postMessage('lys-wide'+(v?.videoWidth>v?.videoHeight?1:0));
      document.documentElement.requestFullscreen().catch(()=>{});
    }
    else askFull?.();
  };
  // The video that filled the screen from its place in the page, to which the keys then return.
  let back=null;
  // Told when the player closes.
  let ends=[];
  // `inline` puts it in the page, over the player of the site. `once` closes it with the full screen.
  const open=(v,inline=false,once=false)=>{
    close();hide();
    const root=v.getRootNode(),area=inline?placeOf(v):null;
    if(inline&&isAdvert(v,area))return false;
    if(!('adoptedStyleSheets' in root))return false;
    // A page of its own holds the keyboard until the player closes, even if the video changes.
    const before={controls:v.controls,focus:document.activeElement,popover:v.getAttribute('popover'),overflow:document.documentElement.style.overflow};
    const {host,root:inside}=box(),stop=new AbortController,on=(target,name,f,more)=>target.addEventListener(name,f,{signal:stop.signal,...more});
    const said=el('div',{class:'said',role:'status'}),time=el('button',{class:'time',title:T.player_time_left,onclick:e=>e.isTrusted&&setLook({time_left:!prefs.time_left})}),title=el('span',{class:'title'}),words=el('span'),subtitles=el('div',{class:'subtitles',hidden:''},words);
    let quiet=0,idle=0,dragging=false;
    const say=(text,ms=700)=>{said.textContent=text;said.classList.add('on');clearTimeout(quiet);quiet=setTimeout(()=>said.classList.remove('on'),ms)};
    // The sound can also have been taken down to nothing, here or by the site.
    let loud=v.volume||.5;
    const mute=()=>{if(v.muted||!v.volume){v.muted=false;if(!v.volume)v.volume=loud}else v.muted=true};
    const isLive=()=>!Number.isFinite(v.duration);
    const pulse=el('div',{class:'pulse','aria-hidden':'true'});
    const toggle=()=>{
      draw(pulse,v.paused?'play':'pause').animate([{opacity:1,transform:'scale(.8)'},{opacity:0,transform:'scale(1.3)'}],{duration:500,easing:'ease-out'});
      if(v.paused)play.call(v).catch(()=>{});else v.pause();
    };
    // Netflix stops with an error when its video is moved without its player.
    let later=0,aim=null;
    const goTo=s=>{
      let p;
      try{p=netflixOf()}catch{}
      clearTimeout(later);
      if(typeof p?.seek==='function'){aim=s;later=setTimeout(()=>{aim=null;p.seek(Math.round(s*1000))},150)}else v.currentTime=s;
    };
    const jump=s=>{if(isLive())return;goTo(Math.min(Math.max((aim??v.currentTime)+s,0),v.duration));say((s>0?'+':'−')+Math.abs(s)+' s')};
    const setVolume=x=>{v.volume=Math.min(Math.max(x,0),1);v.muted=!v.volume;say(Math.round(v.volume*100)+' %')};
    const setSpeed=step=>{
      const near=SPEEDS.reduce((a,b)=>Math.abs(b-v.playbackRate)<Math.abs(a-v.playbackRate)?b:a);
      putSpeed(SPEEDS[Math.min(Math.max(SPEEDS.indexOf(near)+step,0),SPEEDS.length-1)]);
    };
    const putSpeed=x=>{v.playbackRate=x;say('×'+x);if(prefs.keep_speed)setLook({speed:x})};
    // The speed chosen before, once for each video. Not for an advert, which the site could then start again.
    const keepSpeed=()=>{if(isLookKnown&&prefs.keep_speed&&v.readyState&&!isLive()&&v.playbackRate!==prefs.speed&&!isAdvert(v,area))v.playbackRate=prefs.speed};
    const fill=()=>{
      if(!inline||document.fullscreenElement)return full();
      open(v,false,document.fullscreenEnabled);full();back=v;
    };
    // The phone puts what fills the screen in a small window.
    const shrink=()=>{
      const ask=()=>self.chrome?.webview?.postMessage('lys-float');
      if(document.fullscreenElement)return ask();
      document.addEventListener('fullscreenchange',()=>setTimeout(ask,400),{once:true});fill();
    };
    const float=()=>{v.disablePictureInPicture=false;v.requestPictureInPicture().then(()=>close(),()=>say(T.no_video))};
    const other=()=>{const all=[...known].filter(x=>usable(x)&&(!isPicture(x)||x===v));return all[(all.indexOf(v)+1)%all.length]};
    const next=()=>{const x=other();if(x&&x!==v){v.pause();carry=true;open(x,inline);play.call(x).catch(()=>{})}};

    // The first click waits a moment, as it may be half of a double one.
    let click=0;
    // One touch shows or hides the buttons, a second one at a side jumps, and a finger that stays goes twice as fast.
    let wasIdle=false,touched=0,touchedAt=0,holding=0,usual=0;
    const touch=e=>{
      const r=player.getBoundingClientRect(),part=(e.clientX-r.left)/r.width,way=part<.35?-1:part>.65?1:0,again=e.timeStamp-touched<320&&way===touchedAt;
      touched=again&&!way?0:e.timeStamp;touchedAt=way;
      if(!menu.hidden)menu.hidden=true;
      else if(again)way?jump(way*prefs.jump):toggle();
      else if(!wasIdle&&!v.paused)click=setTimeout(()=>{if(shown===v&&!v.paused)player.classList.add('idle')},320);
    };
    const release=()=>{clearTimeout(holding);if(usual){v.playbackRate=usual;usual=0;touched=0}};
    const press=()=>{
      wasIdle=player.classList.contains('idle');
      release();
      holding=setTimeout(()=>{if(shown===v&&!v.paused&&!isLive()){usual=v.playbackRate;v.playbackRate=2;say('×2',1e6)}},500);
    };
    const tap=e=>{
      if(!e.isTrusted)return;
      if(T.touch){clearTimeout(click);return touch(e)}
      clearTimeout(click);
      if(!menu.hidden)menu.hidden=true;
      else if(e.detail<2)click=setTimeout(()=>{if(shown===v)toggle()},230);
    };
    let skip=null;
    const lowerSkip=()=>{
      if(!skip)return;
      const {e,style,popover}=skip;
      skip=null;
      try{if(e.matches(':popover-open'))e.hidePopover()}catch{}
      if(popover===null)e.removeAttribute('popover');else e.setAttribute('popover',popover);
      if(style===null)e.removeAttribute('style');else e.setAttribute('style',style);
    };
    const showSkip=()=>{
      if(skip&&(!skip.e.isConnected||!skip.e.matches(':popover-open')||!isDrawn(skip.e)))lowerSkip();
      if(skip)return;
      const [e]=around(v,SKIP,e=>isDrawn(e)&&e.offsetWidth>0);
      if(!e)return;
      skip={e,style:e.getAttribute('style'),popover:e.getAttribute('popover')};
      e.setAttribute('popover','manual');
      for(const [k,x] of Object.entries({position:'fixed',inset:'auto 24px 110px auto',margin:'0',transform:'none','z-index':'2147483647','pointer-events':'auto'}))e.style.setProperty(k,x,'important');
      try{e.showPopover()}catch{lowerSkip()}
    };

    const playKey=key('pause',T.player_toggle,toggle),soundKey=key('sound',T.mute,mute);
    const jumps=[-1,1].map(way=>key(way<0?'back':'forward',way<0?T.player_back:T.player_forward,()=>jump(way*prefs.jump),'jump'));
    for(const k of jumps)k.append(el('span',{'aria-hidden':'true'}));
    const speed=el('button',{title:T.speed,'aria-label':T.speed,'aria-haspopup':'menu',class:'wide',onclick:e=>e.isTrusted&&!closes(speed)&&showMenu(speed,speeds())});
    const speeds=()=>SPEEDS.map(x=>['×'+x,v.playbackRate===x,()=>putSpeed(x)]);
    const quality=el('button',{title:T.player_quality,'aria-label':T.player_quality,'aria-haspopup':'menu',onclick:e=>e.isTrusted&&choose()});
    const menu=el('div',{class:'menu',role:'menu',hidden:''});
    let opener=quality;
    // Each line: its name, whether it is the one in use, and what it does. A line without a use is the title of those that follow.
    const showMenu=(button,lines)=>openMenu(button,lines.map(([name,on,use])=>!use?el('div',{class:'group',role:'presentation'},name):el('button',{role:'menuitemradio','aria-checked':on,onclick:e=>{
      if(!e.isTrusted)return;
      menu.hidden=true;button.focus();use(name);
    }},name)));
    const openMenu=(button,lines,first)=>{
      opener=button;
      menu.setAttribute('aria-label',button.title);
      menu.replaceChildren(...lines);
      menu.hidden=false;
      // Above its button, as far as the player goes.
      const all=player.getBoundingClientRect(),at=button.getBoundingClientRect(),edge=inline?12:18;
      menu.style.right=Math.max(edge,Math.min(all.right-(at.left+at.right)/2-menu.offsetWidth/2,all.width-menu.offsetWidth-edge))+'px';
      (first||menu.querySelector('[role=menuitemradio][aria-checked=true]')||menu.querySelector('button')).focus();
    };
    const closes=button=>!menu.hidden&&((menu.hidden=true),opener===button);
    const choose=()=>{
      if(closes(quality))return;
      const q=qualityOf(v);
      if(!q||q.list.length<2)return say(T.player_quality_only);
      const line=(name,id)=>[name,q.now===id,()=>{try{q.set(id);say(name)}catch{say(T.player_quality_only)}}];
      showMenu(quality,[...q.fixed?[]:[line(T.player_quality_auto,null)],...q.list.map(x=>line(x.name,x.id))]);
    };
    const language=key('language',T.player_language,()=>chooseLanguage());
    language.setAttribute('aria-haspopup','menu');
    let asking=false;
    const chooseLanguage=async()=>{
      if(asking||closes(language))return;
      asking=true;
      let all={};
      try{all=await languagesOf(v)}catch{}
      asking=false;
      if(shown!==v||!player.isConnected)return;
      const failed=()=>say(T.player_language_only,3000);
      const part=(title,x)=>!x?.list.length||x.list.length+x.none<2?[]:[[title],...[...x.none?[{id:null,name:T.player_subtitles_off}]:[],...x.list].map(y=>
        [y.name,x.now===y.id,async()=>{try{await x.set(y.id);say(y.name)}catch{failed()}}])];
      const lines=[...part(T.player_language_sound,all.sound),...part(T.player_subtitles,all.words)];
      if(!lines.length)return failed();
      wake();showMenu(language,lines);
    };
    // The settings. A choice in one of its menus goes back to the first one, on the same line.
    const settings=key('settings',T.player_settings,()=>{if(!closes(settings))showSettings()});
    settings.setAttribute('aria-haspopup','menu');
    const showSettings=(at=0)=>{
      const part=(name,value,choices)=>(i=>el('button',{role:'menuitem','aria-haspopup':'menu',class:'more',onclick:e=>{
        if(!e.isTrusted)return;
        showMenu(settings,choices().map(([name,on,use])=>[name,on,()=>{use();showSettings(i)}]));
        menu.prepend(el('button',{role:'menuitem',class:'return',onclick:e=>e.isTrusted&&showSettings(i)},name));
      }},name,el('span',{class:'value'},value)));
      const turns=(name,on,use)=>(i=>el('button',{role:'menuitemcheckbox','aria-checked':on,onclick:e=>{if(e.isTrusted){use(!on);showSettings(i)}}},name));
      const pick=(key,options)=>()=>options.map(([x,name])=>[name,prefs[key]===x,()=>setLook({[key]:x})]);
      const seconds=[5,10,15,30].map(x=>[x,x+' s']),sizes=[75,100,125,150,200].map(x=>[x,x+' %']);
      const pictures=Object.keys(PICTURES).map(x=>[x,T['player_picture_'+x]]);
      const lines=[
        !isLive()&&part(T.speed,'×'+v.playbackRate,speeds),
        !isLive()&&turns(T.player_keep_speed,prefs.keep_speed,on=>setLook({keep_speed:on,speed:v.playbackRate})),
        !isLive()&&turns(T.player_loop,v.loop,on=>{v.loop=on;if(on)looped.add(v);else looped.delete(v)}),
        part(T.player_jump,prefs.jump+' s',pick('jump',seconds)),
        // In the page, the site chooses.
        !inline&&part(T.player_picture,T['player_picture_'+prefs.picture],pick('picture',pictures)),
        part(T.player_words_size,prefs.words_size+' %',pick('words_size',sizes)),
        turns(T.player_words_box,prefs.words_box,on=>setLook({words_box:on})),
        turns(T.player_time_left,prefs.time_left,on=>setLook({time_left:on})),
      ].filter(Boolean).map((make,i)=>make(i));
      openMenu(settings,lines,lines[at]);
      wake();
    };
    const canAnime=!T.touch||!!navigator.gpu;
    const anime=el('button',{title:T.player_anime,'aria-label':T.player_anime,'aria-haspopup':'menu','aria-pressed':false,class:'anime',onclick:e=>e.isTrusted&&chooseAnime()},'Anime4K');
    let canvas=null,stopAnime=()=>{},pressed=false;
    const chooseAnime=()=>{
      if(!navigator.gpu)return say(T.player_anime_none,3000);
      if(v.mediaKeys)return say(T.player_anime_protected,3000);
      if(closes(anime))return;
      showMenu(anime,['off',...MODES].map(x=>[T['player_anime_'+x],(animeMode||'off')===x,name=>{pressed=true;say(name);askAnime(x)}]));
    };
    applyAnime=()=>{
      stopAnime();stopAnime=()=>{};
      canvas?.remove();canvas=null;
      anime.setAttribute('aria-pressed',false);
      const graph=graphs.get(animeMode);
      if(!graph)return;
      canvas=el('canvas',{'aria-hidden':true});player.prepend(canvas);
      if(inline)fit();else canvas.style.objectFit=PICTURES[prefs.picture];
      anime.setAttribute('aria-pressed',true);
      stopAnime=animate(v,graph,canvas,why=>{
        // Not asked again on this page. The choice stays for the next one.
        animeMode='off';applyAnime();
        // Only to who has just chosen it, not for the choice of another day.
        if(pressed)say(T['player_anime_'+(why||'none')]+(why==='slow'&&cardName?` (${cardName})`:''),why==='slow'?6000:3000);
      });
    };
    const nextKey=key('next',T.player_next_video,next);
    const seek=el('input',{type:'range',class:'seek',min:0,max:1000,step:1,'aria-label':T.player_position});
    const volume=el('input',{type:'range',class:'volume',min:0,max:100,step:1,'aria-label':T.player_volume});
    on(seek,'input',e=>{if(e.isTrusted&&!isLive()){dragging=true;goTo(seek.value/1000*v.duration);refresh()}});
    on(seek,'change',()=>dragging=false);
    // The time under the mouse. The middle of the thumb never reaches the ends of the bar.
    const at=el('div',{class:'at','aria-hidden':'true',hidden:''});
    on(seek,'pointermove',e=>{
      const r=seek.getBoundingClientRect(),part=Math.min(Math.max((e.clientX-r.left-7)/(r.width-14),0),1);
      at.textContent=clock(part*v.duration);at.hidden=isLive();
      const half=at.offsetWidth/2;
      at.style.left=Math.min(Math.max(e.clientX-r.left,half),r.width-half)+'px';
    });
    for(const name of ['pointerleave','pointercancel'])on(seek,name,()=>at.hidden=true);
    // Brought back to where it was, the bar tells of no change.
    for(const name of ['pointerup','pointercancel','blur'])on(seek,name,()=>dragging=false);
    // One that is moved goes through every level on its way down.
    on(volume,'pointerdown',()=>{loud=v.volume||loud});
    on(volume,'input',e=>e.isTrusted&&setVolume(volume.value/100));
    soundKey.classList.add('sound');
    const keys=[playKey,...jumps,soundKey,volume,time,el('span',{class:'gap'}),speed,...canAnime?[anime]:[],language,quality,settings,nextKey];
    if(T.touch&&self===top&&canFull())keys.push(key('float',T.float_video,shrink,'float'));
    if(document.pictureInPictureEnabled)keys.push(key('float',T.float_video,float,'float'));
    const fullKey=key('full',T.full_screen,fill);
    if(canFull())keys.push(fullKey);
    const turning=el('div',{class:'turn','aria-hidden':'true'});
    const player=el('div',{class:inline?'player inline idle':'player',role:inline?'region':'dialog','aria-label':T.video_player,tabindex:-1},
      turning,
      el('div',{class:'top'},title,inline?key('site',T.player_site,()=>{left.set(v,9);close()}):key('close',T.close,()=>close())),
      el('div',{class:'screen',onclick:tap,...T.touch?{onpointerdown:press,onpointerup:()=>{const held=usual;release();if(held)say('×'+held)},onpointercancel:release,oncontextmenu:e=>e.preventDefault()}:{ondblclick:e=>e.isTrusted&&fill()}},el('div',{class:'wheel','aria-hidden':'true'}),pulse,said),subtitles,
      el('div',{class:'bottom'},el('div',{class:'line'},seek,at),el('div',{class:'row'},...keys)),menu);
    inside.append(player);
    let sped=false;
    applyLook=()=>{
      jumps.forEach((k,i)=>{
        const name=(i?T.player_forward:T.player_back).replace('10',prefs.jump);
        k.title=name;k.setAttribute('aria-label',name);k.lastChild.textContent=prefs.jump;
      });
      subtitles.style.setProperty('--size',prefs.words_size/100);
      subtitles.classList.toggle('bare',!prefs.words_box);
      if(!inline){
        v.setAttribute(FILLS,PICTURES[prefs.picture]);
        if(canvas)canvas.style.objectFit=PICTURES[prefs.picture];
      }
      if(isLookKnown&&!sped){sped=true;keepSpeed()}
      refresh();
    };

    // A fade covers the cut when the site starts the next episode by itself.
    let episode=navigator.mediaSession?.metadata?.title||document.title,watched=0,pending=0,turnWait=0,turnUntil=0;
    const turn=()=>{
      if(matchMedia('(prefers-reduced-motion: reduce)').matches)return;
      turning.classList.add('on');
      const started=performance.now();
      turnUntil=started+1600;
      clearTimeout(turnWait);
      const ready=()=>{
        if(shown!==v)return;
        // Long enough to be seen, even when the next picture is already there.
        const held=performance.now()-started<280;
        if(!held&&(!v.paused&&v.readyState>=2&&v.currentTime>0||performance.now()>turnUntil)){turning.classList.remove('on');return}
        turnWait=setTimeout(ready,80);
      };
      ready();
    };

    const refresh=()=>{
      // The site can go on to the next episode by itself.
      const name=navigator.mediaSession?.metadata?.title||document.title;
      if(title.textContent!==name)title.textContent=name;
      if(v.currentTime>watched)watched=v.currentTime;
      if(v.ended)watched=Math.max(watched,2);
      // The title of the next episode, once the film has gone back to its start.
      if(name&&name!==episode){
        episode=name;
        if(watched>.5)pending=performance.now();
      }
      if(pending&&v.currentTime<3&&performance.now()-pending<2500){pending=0;watched=0;turn()}
      else if(pending&&performance.now()-pending>=2500)pending=0;
      // A canvas would cover those that the engine or the site draws.
      const text=inline&&!canvas?'':subtitlesOf(v,!!canvas);
      if(words.textContent!==text)words.textContent=text;
      subtitles.hidden=!text;
      if(!inline)showSkip();
      const live=isLive(),part=live||!v.duration?0:v.currentTime/v.duration;
      if(!dragging)seek.value=part*1000;
      seek.style.setProperty('--part',part);
      let load=0;
      for(let i=0;!live&&i<v.buffered.length;i++)if(v.buffered.start(i)<=v.currentTime+.5)load=Math.max(load,v.buffered.end(i)/v.duration||0);
      seek.style.setProperty('--load',Math.min(load,1));
      player.classList.toggle('busy',!v.paused&&!v.ended&&v.readyState<3);
      seek.setAttribute('aria-valuetext',clock(v.currentTime));
      seek.hidden=live;
      time.textContent=live?T.player_live:clock(v.currentTime)+' / '+(prefs.time_left?'−'+clock(v.duration-v.currentTime):clock(v.duration));
      const level=v.muted?0:v.volume*100;
      volume.value=level;volume.style.setProperty('--part',level/100);
      if(playKey.state!==v.paused)draw(playKey,(playKey.state=v.paused)?'play':'pause');
      const heard=!level?'muted':level<50?'low':'sound',size=document.fullscreenElement?'small':'full';
      if(soundKey.state!==heard)draw(soundKey,soundKey.state=heard);
      if(fullKey.state!==size)draw(fullKey,fullKey.state=size);
      speed.textContent='×'+v.playbackRate;
      quality.textContent=nameOf(v.videoWidth,v.videoHeight)||T.player_quality;
      const x=other();
      nextKey.hidden=!x||x===v;
    };
    const wake=()=>{
      // A key can have closed this player, or opened another one.
      if(shown!==v)return;
      player.classList.remove('idle');if(!inline)v.setAttribute(MARK,'controls');
      clearTimeout(idle);
      idle=setTimeout(()=>{if(!v.paused&&!dragging&&menu.hidden){player.classList.add('idle');if(!inline)v.setAttribute(MARK,'')}},2600);
    };
    // The one that comes last is above. Full screen takes that place, so both are shown again after it.
    const raise=()=>{lowerSkip();for(const e of [v,host]){if(e.matches(':popover-open'))e.hidePopover();e.showPopover()}player.focus({preventScroll:true})};

    close=()=>{
      close=()=>{};
      stopAnime();applyAnime=applyLook=()=>{};
      stop.abort();release();clearTimeout(quiet);clearTimeout(idle);clearTimeout(click);clearTimeout(turnWait);clearInterval(follow);lowerSkip();
      if(inline){
        host.remove();veil(false);v.controls=before.controls;
        root.adoptedStyleSheets=[...root.adoptedStyleSheets].filter(s=>s!==instead);
        shown=null;isInline=false;
        return;
      }
      if(document.fullscreenElement===document.documentElement)document.exitFullscreen().catch(()=>{});
      host.remove();
      try{if(v.matches(':popover-open'))v.hidePopover()}catch{}
      v.removeAttribute(MARK);v.removeAttribute(FILLS);
      if(before.popover===null)v.removeAttribute('popover');else v.setAttribute('popover',before.popover);
      v.controls=before.controls;
      document.documentElement.style.overflow=before.overflow;
      root.adoptedStyleSheets=[...root.adoptedStyleSheets].filter(s=>s!==over);
      shown=null;takeKeys=()=>{};
      for(const f of ends.splice(0))f();
      before.focus?.focus?.({preventScroll:true});
      if(replacing)setTimeout(()=>{if(!shown)take(canReplace(v)?v:undefined)});
    };
    // Hides the player of the site, or gives it back.
    const veiled=new Set;
    const veil=on=>{
      if(!on){
        for(const e of veiled)e.removeAttribute(VEILED);
        veiled.clear();area?.removeAttribute(PLACE);v.removeAttribute(PLACE);
        return;
      }
      v.setAttribute(PLACE,'');
      if(area){if(!area.hasAttribute(PLACE))area.setAttribute(PLACE,getComputedStyle(area).position);return}
      // Without a box of its own, only what is inside the video.
      const r=v.getBoundingClientRect();
      for(const e of (v.parentNode||root).children){
        if(e===v||e===host||veiled.has(e)||e.matches(CAPTIONS))continue;
        const x=e.getBoundingClientRect();
        if(x.width&&x.left>=r.left-4&&x.right<=r.right+4&&x.top>=r.top-4&&x.bottom<=r.bottom+4){e.setAttribute(VEILED,'');veiled.add(e)}
      }
    };
    const fit=()=>{
      const r=(area||v).getBoundingClientRect(),h=host.getBoundingClientRect(),px=(k,x)=>host.style.setProperty(k,x+'px','important');
      if(!h.width&&!h.height&&!host.offsetParent)return;
      if(Math.abs(r.left-h.left)>.5)px('left',(parseFloat(host.style.left)||0)+r.left-h.left);
      if(Math.abs(r.top-h.top)>.5)px('top',(parseFloat(host.style.top)||0)+r.top-h.top);
      if(Math.abs(r.width-h.width)>.5)px('width',r.width);
      if(Math.abs(r.height-h.height)>.5)px('height',r.height);
      if(!canvas)return;
      // The video may be larger or smaller than its player.
      const x=v.getBoundingClientRect();
      canvas.style.cssText=`left:${x.left-r.left}px;top:${x.top-r.top}px;width:${x.width}px;height:${x.height}px;object-fit:${getComputedStyle(v).objectFit}`;
    };
    const followInline=()=>{
      // A site that takes the player out again and again gets its own back.
      if(!v.isConnected||!host.isConnected||area&&!area.contains(v)){left.set(v,(left.get(v)||0)+1);carry=replacing;return close()}
      if(isAdvert(v,area))return close();
      if(v.controls)v.controls=false;
      veil(true);fit();refresh();
    };
    const follow=setInterval(()=>{
      if(inline)return followInline();
      // The site took the video away, or closed what holds it.
      if(!v.isConnected||!v.matches(':popover-open')||!host.isConnected){carry=replacing&&!v.isConnected;close()}else refresh();
    },250);

    shown=v;isInline=inline;
    if(carry){carry=false;turn()}
    const focus=()=>{window.focus();player.blur();player.focus({preventScroll:true})};
    // The frames around take the focus a moment later, from other processes.
    takeKeys=()=>{focus();for(const time of [60,180])setTimeout(()=>{if(shown===v&&!document.hasFocus())focus()},time)};
    if(inline){
      root.adoptedStyleSheets=[...root.adoptedStyleSheets,instead];
      v.controls=false;
      // Its place is written on it, which the rule for the others would forbid.
      host.setAttribute('placed','');
      for(const [k,x] of Object.entries({position:'absolute',display:'block',visibility:'visible',opacity:'1',transform:'none',filter:'none','pointer-events':'auto','max-width':'none','max-height':'none','min-width':'0','min-height':'0',transition:'none',left:'0px',top:'0px',width:'10px',height:'10px',margin:'0',padding:'0',border:'0',background:'none','z-index':'2147483647'}))host.style.setProperty(k,x,'important');
      (area||v.parentNode).append(host);
      veil(true);fit();
      // The site must not take the clicks for its own player.
      for(const name of ['click','dblclick','mousedown','mouseup','pointerdown','pointerup','touchstart','touchend'])on(host,name,e=>e.stopPropagation());
      on(host,'pointerdown',()=>{if(!host.contains(document.activeElement)&&!inside.activeElement)player.focus({preventScroll:true})});
      // A finger always leaves.
      on(host,'pointerleave',e=>{if(e.pointerType!=='touch'&&!v.paused&&!dragging&&menu.hidden)player.classList.add('idle')});
      const sizes=new ResizeObserver(fit);
      sizes.observe(area||v);stop.signal.addEventListener('abort',()=>sizes.disconnect());
    }else{
    root.adoptedStyleSheets=[...root.adoptedStyleSheets,over];
    v.setAttribute(MARK,'');v.setAttribute('popover','manual');v.controls=false;
    host.setAttribute('popover','manual');
    // The host covers the page, so the site gets none of the clicks.
    for(const [k,x] of Object.entries({position:'fixed',inset:'0',width:'100vw',height:'100vh',margin:'0',padding:'0',border:'0',background:'none',overflow:'hidden'}))host.style.setProperty(k,x,'important');
    document.documentElement.append(host);
    document.documentElement.style.overflow='hidden';
    try{raise()}catch{close();return false}
    on(document,'fullscreenchange',()=>{if(once&&!document.fullscreenElement)return close();try{raise()}catch{close()}});
    }
    for(const name of ['timeupdate','play','pause','volumechange','ratechange','durationchange','seeked','resize','progress','waiting','playing'])on(v,name,refresh);
    on(v,'loadedmetadata',keepSpeed);
    on(host,'pointermove',wake);on(host,'pointerdown',()=>{wake();if(!inline&&!document.hasFocus())takeKeys()});
    // Before the shortcuts of the site.
    on(window,'keydown',e=>{
      if(!e.isTrusted||e.ctrlKey||e.altKey||e.metaKey)return;
      // In the page, the keys are for the site until the player is clicked.
      if(inline&&!inside.activeElement)return;
      const range=inside.activeElement?.type==='range',button=inside.activeElement?.tagName==='BUTTON';
      const uses={Escape:()=>!menu.hidden?(menu.hidden=true,opener.focus()):document.fullscreenElement?document.exitFullscreen():inline?inside.activeElement.blur():close(),k:toggle,m:mute,f:fill,
        ArrowLeft:()=>jump(-prefs.jump),ArrowRight:()=>jump(prefs.jump),j:()=>jump(-prefs.jump),l:()=>jump(prefs.jump),ArrowUp:()=>setVolume(v.volume+.05),ArrowDown:()=>setVolume(v.volume-.05),
        '<':()=>setSpeed(-1),'>':()=>setSpeed(1),n:next,q:choose,a:chooseAnime,c:chooseLanguage,s:()=>{if(!closes(settings))showSettings()}};
      if(!button)uses[' ']=toggle;
      if(!inline||uses[e.key.length===1?e.key.toLowerCase():e.key]||button||range)e.stopImmediatePropagation();
      if(!menu.hidden&&(e.key==='ArrowUp'||e.key==='ArrowDown')){
        const lines=[...menu.querySelectorAll('button')],i=lines.indexOf(inside.activeElement)+(e.key==='ArrowDown'?1:-1);
        e.preventDefault();lines.at(i%lines.length).focus();
        return wake();
      }
      // On the bar of the time too, where the engine would only move by a thousandth.
      const skips=inside.activeElement===seek&&/^Arrow(Left|Right)$/.test(e.key);
      if(e.key==='Tab'||range&&e.key.startsWith('Arrow')&&!skips||button&&(e.key===' '||e.key==='Enter'))return wake();
      const use=uses[e.key.length===1?e.key.toLowerCase():e.key];
      if(use){e.preventDefault();use();if(shown)wake()}
    },{capture:true});
    for(const name of ['keyup','keypress'])on(window,name,e=>e.isTrusted&&(!inline||inside.activeElement)&&e.stopImmediatePropagation(),{capture:true});
    applyLook();if(!inline)wake();
    else{if(back===v)player.focus({preventScroll:true});back=null}
    // What Lys already said can have changed since.
    askLook();
    // The choice that the user made on this site before.
    if(animeMode!==undefined)applyAnime();else if(navigator.gpu)askAnime('');
    return true;
  };

  // Sent by the menu of Lys, which gets `ok` or `none`. A video of another site is in a frame, which has this script too.
  // It answers `open`, `closed` or nothing, then `closed` once its player is over.
  const ASK='lys-player-open';
  const press=()=>{
    const v=videos()[0];
    return v&&open(v)?'open':'';
  };
  // The largest one wins, here or in a frame: beside a film there is often an advert, or a trailer that is out of sight.
  const choose=async()=>{
    if(shown&&!isInline){close();return 'closed'}
    if(front.of)return pressFrames();
    document.querySelectorAll('video').forEach(note);
    const v=videos().filter(isShown).sort((a,b)=>area(b)-area(a)||a.paused-b.paused)[0];
    const frame=Math.max(0,...[...document.querySelectorAll('iframe')].filter(f=>leads.has(f.contentWindow)).map(area));
    if(v&&area(v)>=frame&&open(v))return 'open';
    return await pressFrames()||(v&&open(v)?'open':press());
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
      lower=()=>{};takeKeys=()=>{};front.of=null;
      if(document.fullscreenElement===document.documentElement)document.exitFullscreen().catch(()=>{});
      stop.abort();
      f.removeAttribute(MARK);
      for(const e of around)e.removeAttribute(AROUND);
      document.adoptedStyleSheets=[...document.adoptedStyleSheets].filter(s=>s!==front);
      for(const f of ends.splice(0))f();
    };
    document.adoptedStyleSheets=[...document.adoptedStyleSheets,front];
    front.of=w;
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
    for(const f of new Set([...(front.of?[front.of]:[]),...[...leads].reverse(),...large.map(f=>f.contentWindow)])){
      if(f.closed){leads.delete(f);continue}
      const {port1,port2}=new MessageChannel;
      let answered=false;
      const answer=new Promise(r=>{
        port1.onmessage=e=>{if(answered){if(e.data==='closed')lower();else if(e.data==='full'&&f===front.of)full()}else{answered=true;if(e.data==='open')lift(f,port1);r(e.data)}};
        setTimeout(r,leads.has(f)?3000:700,'');
      });
      f.postMessage(ASK,'*',[port2]);
      const a=await answer;
      if(a==='open'||a==='closed')return a;
    }
    return '';
  };
  addEventListener('lys-player',async e=>{const answer=e.detail;if(typeof answer==='function'){const a=await choose();if(a==='open')takeKeys();answer(a?'ok':'none')}});
  // At worst, a site opens the player over its own frame.
  addEventListener('message',async e=>{
    if(e.data!==ASK||self===top||e.source!==parent||!e.ports[0])return;
    e.stopImmediatePropagation();
    const port=e.ports[0];
    askFull=()=>port.postMessage('full');
    const a=await choose();
    port.onmessage=e=>{if(e.data==='keys')takeKeys()};
    port.postMessage(a);
    if(a==='open')ends.push(()=>port.postMessage('closed'));
  });
})
