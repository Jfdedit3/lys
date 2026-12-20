/* Runs in every website before its own scripts. It only reports facts to Lys, never page content. */
(()=>{
  const host=window.chrome?.webview;
  if(!host)return;
  const tell=m=>host.postMessage(m);
  // Pages with unsaved input are never unloaded.
  addEventListener('input',e=>e.isTrusted&&tell('nav-input'),{once:true,capture:true});
  if(self===top)addEventListener('focusin',e=>{
    const i=e.target;
    if(!e.isTrusted||!(i instanceof HTMLInputElement))return;
    const name=/^(text|email|tel)$/.test(i.type)&&(/username|email/.test(i.autocomplete)||i.form?.querySelector('input[type=password]'));
    if(i.type==='password'||name)tell('nav-login');
  },true);

  // Alt and a click open a link over the page, with Shift beside it.
  if(self===top)addEventListener('click',e=>{
    if(!e.isTrusted||!e.altKey||e.ctrlKey||e.button)return;
    const a=e.composedPath().find(x=>x instanceof HTMLAnchorElement&&/^https?:/.test(x.href));
    if(!a)return;
    e.preventDefault();e.stopImmediatePropagation();
    tell((e.shiftKey?'nav-beside':'nav-glance')+a.href);
  },true);

  // A sign-in form goes to Lys when the user sends it, so that Lys can offer to save the password.
  if(self===top){
    const secrets=new WeakSet,names='input:not([type]),input[type=text],input[type=email],input[type=tel]';
    const isSecret=e=>e.type==='password'||secrets.has(e),shown=e=>e.getClientRects().length;
    let typed='',timer=0;
    addEventListener('input',e=>{
      const i=e.target;
      if(!e.isTrusted||!(i instanceof HTMLInputElement))return;
      if(isSecret(i))secrets.add(i);else if(i.matches(names))typed=i.value;
    },true);
    const sent=from=>{
      const scope=from.form||from.closest('form')||document;
      const filled=[...scope.querySelectorAll('input')].filter(e=>e.value&&shown(e)),found=filled.filter(isSecret);
      if(!found.length)return;
      // The new password is the one typed twice.
      const twice=found.find((e,i)=>found.slice(i+1).some(x=>x.value===e.value));
      const secret=twice||found.find(e=>e.autocomplete==='new-password')||found[0];
      const name=filled.filter(e=>e.matches(names)&&!isSecret(e)&&e.compareDocumentPosition(secret)&4).pop();
      tell('nav-sent'+JSON.stringify([name?name.value:typed,secret.value]));
      // Without a new page, the form goes away once the site has accepted it.
      let left=20;clearInterval(timer);
      timer=setInterval(()=>{
        if(![...document.querySelectorAll('input')].some(e=>isSecret(e)&&shown(e))){clearInterval(timer);tell('nav-signed')}
        else if(!--left)clearInterval(timer);
      },500);
    };
    addEventListener('submit',e=>sent(e.target),true);
    addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='Enter'&&e.target instanceof HTMLInputElement&&isSecret(e.target))sent(e.target)},true);
    addEventListener('click',e=>{
      const b=e.isTrusted&&e.target instanceof Element&&e.target.closest('button,input[type=submit],[role=button]');
      if(b)sent(b);
    },true);
  }

  // What plays here can be followed and paused from another tab.
  if(self===top&&self.HTMLMediaElement){
    const session=navigator.mediaSession,handlers={},proto=HTMLMediaElement.prototype;
    let playing=null,last='',timer=0;
    if(session){
      const set=session.setActionHandler;
      session.setActionHandler=function(name,f){const r=set.apply(this,arguments);handlers[name]=f;report();return r};
    }
    const report=()=>{
      if(!playing)return;
      const data=session?.metadata,paused=playing.paused||playing.ended;
      const now=JSON.stringify({title:(data?.title||document.title).slice(0,300),artist:(data?.artist||'').slice(0,200),paused,video:!!playing.videoWidth&&playing.isConnected,previous:!!handlers.previoustrack,next:!!handlers.nexttrack});
      if(now!==last)tell('nav-player'+(last=now));
      if(paused){clearInterval(timer);timer=0}else timer||=setInterval(report,2000);
    };
    // Silent or very short sounds, like the one of a button, are not worth a player.
    const heard=e=>!e.muted&&e.volume>0&&!(e.duration<8);
    const follow=e=>{
      if(!(e instanceof HTMLMediaElement))return;
      if(e!==playing&&(e.paused||!heard(e)||playing&&!playing.paused&&heard(playing)))return;
      playing=e;report();
    };
    for(const name of ['play','playing','pause','ended','volumechange','loadedmetadata'])addEventListener(name,e=>follow(e.target),true);
    // Players often keep their sound out of the page, where its events cannot be seen.
    const loose=new WeakSet,play=proto.play;
    proto.play=function(){
      if(!this.isConnected&&!loose.has(this)){loose.add(this);for(const name of ['playing','pause','ended'])this.addEventListener(name,()=>follow(this))}
      return play.apply(this,arguments);
    };
    host.addEventListener('message',e=>{
      const m=e.data,use=name=>handlers[name]?.({action:name});
      if(typeof m!=='string'||!m.startsWith('lys-')||!playing)return;
      if(m==='lys-previous')use('previoustrack');
      else if(m==='lys-next')use('nexttrack');
      else if(playing.paused&&m==='lys-toggle')playing.play().catch(()=>{});
      else playing.pause();
    });
    addEventListener('pagehide',()=>{if(last)tell('nav-player'+(last=''))});
  }

  // The engine has no event for this, so the tracks given to the page are followed until they stop.
  const media=self.MediaDevices?.prototype,track=self.MediaStreamTrack?.prototype,place=self.Geolocation?.prototype;
  const CAMERA=1,MICROPHONE=2,SCREEN=4,POSITION=8;
  let live=[],last=0,located=0,timer=0;
  const check=()=>{
    live=live.filter(([r])=>r.deref()?.readyState==='live');
    const now=live.reduce((all,[,kind])=>all|kind,located);
    if(now!==last)tell('nav-media'+(last=now));
    if(!live.length){clearInterval(timer);timer=0}else timer||=setInterval(check,2000);
  };
  const follow=(t,kind)=>{live.push([new WeakRef(t),kind]);t.addEventListener('ended',check)};
  const wrap=(object,name,after)=>object[name]=new Proxy(object[name],{apply(f,self,args){const r=Reflect.apply(f,self,args);after(r,self);return r}});
  const given=kind=>r=>r.then(s=>{s.getTracks().forEach(t=>follow(t,kind(t)));check()},()=>{});
  if(media?.getUserMedia&&track){
    wrap(media,'getUserMedia',given(t=>t.kind==='video'?CAMERA:MICROPHONE));
    if(media.getDisplayMedia)wrap(media,'getDisplayMedia',given(()=>SCREEN));
    wrap(track,'stop',check);
    wrap(track,'clone',(copy,t)=>{const x=live.find(([r])=>r.deref()===t);if(x){follow(copy,x[1]);check()}});
  }
  if(place)for(const name of ['getCurrentPosition','watchPosition'])place[name]=new Proxy(place[name],{apply(f,self,[then,...rest]){
    if(typeof then!=='function')return Reflect.apply(f,self,[then,...rest]);
    return Reflect.apply(f,self,[p=>{located=POSITION;check();then(p)},...rest]);
  }});
  addEventListener('pagehide',()=>{if(last)tell('nav-media'+(last=0))});
})();

/* The button of the Chrome Web Store relies on a service of Chrome. Lys adds the extension itself. */
(()=>{
  const host=window.chrome?.webview,store=location.origin==='https://chromewebstore.google.com'&&window.chrome?.webstorePrivate;
  if(!host||!store||self!==top)return;
  const add=(...values)=>{
    host.postMessage('nav-extension');
    const answer=values.at(-1);
    if(typeof answer!=='function')return Promise.resolve('user_cancelled');
    setTimeout(answer,0,'user_cancelled');
  };
  store.beginInstallWithManifest3=store.install=add;
  // Themes are made for Chrome, so Lys covers their pages. The store changes pages without loading them.
  let timer=0,last='';
  const look=()=>{
    timer=0;
    const path=location.pathname,link='a[href*="category/themes"]';
    const theme=/\/category\/themes(\/|$)/.test(path)||path.includes('/detail/')&&[...document.querySelectorAll(link)].some(a=>a.getClientRects().length);
    const now=theme?path:'';
    if(now===last)return;
    last=now;
    host.postMessage('nav-themes'+(theme?1:0));
    if(!theme){document.querySelector('lys-themes')?.remove();document.body.inert=false;document.documentElement.style.overflow=''}
  };
  new MutationObserver(()=>timer||=setTimeout(look,60)).observe(document,{childList:true,subtree:true});
  // Lys asks first, then says what became of the extension.
  if(!window.chrome.management)return;
  let removed=null;
  window.chrome.management.uninstall=(id,...rest)=>{
    host.postMessage('nav-extension-remove'+id);
    const answer=rest.at(-1);
    if(typeof answer==='function')removed=answer;
    else return new Promise(done=>removed=done);
  };
  host.addEventListener('message',e=>{
    if(e.data==='nav-extension-gone'){removed?.();removed=null}
    if(e.data==='nav-extension-kept')location.reload();
  });
})();
