// Tests pages/player.js in a browser: `npm install --no-save playwright-core` then `node tests/player/test.js`,
// with the names of some tests to only run those.
// `CHROME` can hold the path of the browser, and Google Chrome is used otherwise.
const { chromium } = require('playwright-core');
const fs = require('fs'), http = require('http'), path = require('path');
const root = path.join(__dirname, '../..');
const texts = { ...JSON.parse(fs.readFileSync(root + '/locales/en.json')), offer: true };
// As `script` and `player_script` do in Lys. The shadow roots are open here, to look inside.
const source = fs.readFileSync(root + '/pages/player.js', 'utf8').replaceAll("mode:'closed'", "mode:'open'");
const made = texts => `if(self===top)(self.chrome??={}).webview={postMessage:m=>(self.told??=[]).push(m)};
  ${source.slice(source.indexOf('\n(') + 1).trim()}(${JSON.stringify(texts)})`;
const script = made(texts), touchScript = made({ ...texts, touch: true });

const video = (more = '') => `<video id=v src=/video.webm autoplay muted width=800 height=450 ${more}></video>`;
const frame = (page, more = 'allow="autoplay;fullscreen"') => `<iframe id=f style="width:900px;height:500px" src="//localhost:PORT/${page}" ${more}></iframe>`;
const pages = {
  one: `<title>Episode 1</title>${video()}`,
  two: `${video()}<video id=w src=/video.webm muted width=400 height=225></video>`,
  hiddenTrailer: `${frame('one')}<video id=t src=/video.webm style="display:none"></video>`,
  smallAdvert: `${frame('one')}<video id=t src=/video.webm autoplay muted width=240 height=135></video>`,
  largeBesideSmall: `${video()}<iframe id=f style="width:260px;height:160px" src="//localhost:PORT/one" allow=autoplay></iframe>`,
  nested: frame('middle'),
  middle: `<body style="margin:0">${frame('one')}`,
  forbidden: frame('one', 'allow="autoplay;fullscreen \'none\'"'),
  site: `<div style="position:relative;width:800px">${video()}<div class=vjs-text-track-display id=words>Hello there</div>
    <button class=skip-ad-button id=skip onclick="if(event.isTrusted){self.skipped=true;this.remove()}">Skip</button></div>`,
  ownWords: `<div>${video('')}<p id=words>Good morning</p></div><script>const t=v.addTextTrack('subtitles');t.mode='hidden';t.addCue(new VTTCue(0,19,'<i>Good morning</i>'))</script>`,
  // Like YouTube: controls beside the box of the video, which show while it is paused.
  usual: `<style>.html5-video-player{position:relative;width:800px;height:450px}.bar{position:absolute;bottom:0;width:100%;z-index:60;background:red}</style>
    <h1>Title</h1><div class=html5-video-player id=place><div>${video()}</div><div class=bar id=bar>controls</div>
    <div class="ytp-caption-window-container" id=words style="position:absolute;top:200px">Hello</div></div><p id=below style="margin-top:1500px">Comments</p>
    <script>clicks=0;place.addEventListener('click',()=>clicks++)</script>`,
  // Neither a known name nor a box of its own.
  unknown: `<main><h1 id=title>Title</h1>${video('controls')}<div id=bar style="position:absolute;top:400px;left:20px;width:300px">controls</div><p id=below>Text</p></main>`,
  // Like Prime Video: a trailer behind the first title, and a preview over a card.
  previews: `<div id=hero style="position:relative;width:1000px;height:562px"><video id=v src=/video.webm autoplay muted style="width:100%"></video><h1 style="position:absolute;top:200px">A film</h1></div>
    <a href="#film"><video id=w src=/video.webm autoplay muted width=400 height=225></video></a>`,
  small: `<video id=v src=/video.webm autoplay muted width=240 height=135></video>`,
  replacedFrame: `<h1 id=title>Title</h1>${frame('one')}`,
  anime: video('controls style="object-fit:contain"'),
  animeFrame: frame('one'),
  // Another site that does not let its video be read.
  protectedVideo: video(),
  controls: video(),
  // On a phone.
  touchInside: `<meta name=viewport content="width=device-width"><h1>Film</h1><video id=v src=/video.webm autoplay muted loop controls style="width:100%"></video><p id=below>Text</p>`,
  touch: `<title>Film</title><meta name=viewport content="width=device-width"><video id=v src=/video.webm autoplay muted loop style="width:100%"></video><p id=below>Text</p>`,
  settings: `${video()}<script>const t=v.addTextTrack('subtitles');t.mode='showing';t.addCue(new VTTCue(0,19,'Hello'))</script><div class=vjs-text-track-display>Hello</div>`,
  settingsFrame: frame('one'),
  // Netflix and Prime Video start the next episode by themselves.
  autoplay: `<title>Episode 1</title>${video()}`,
  noLanguage: video(),
  fastCard: video(),
  slowCard: video(),
  forbiddenVideo: `<video id=v src="//localhost:PORT/video.webm" autoplay muted width=800 height=450></video>`,
  // The player of Netflix, with a trailer beside the film.
  netflix: `<script>made=[];spoken=[{trackId:'a',displayName:'English'},{trackId:'b',displayName:'Français'}];
    written=[{trackId:'n',displayName:'Off',isNoneTrack:true},{trackId:'s',displayName:'Français (CC)'}];now=[spoken[0],written[0]];
    film={getAudioTrackList:()=>spoken,getAudioTrack:()=>now[0],setAudioTrack:x=>now[0]=x,getTimedTextTrackList:()=>written,getTimedTextTrack:()=>now[1],setTimedTextTrack:x=>now[1]=x,seek:x=>made.push(x)};
    netflix={appContext:{state:{playerApp:{getAPI:()=>({videoPlayer:{getAllPlayerSessionIds:()=>['motion-1','watch-2'],getVideoPlayerBySessionId:x=>x==='watch-2'?film:{}}})}}}}</script>${video()}`,
  // Only a menu of its own, which its button makes and takes away, as on Prime Video.
  ownMenu: `<div style="position:relative;width:800px;height:450px">${video()}<button aria-label="Mute audio" style="position:absolute;bottom:0;left:0" onclick="clicks=9">x</button>
    <button id=b aria-label="Subtitles and audio" style="position:absolute;top:0;right:0">x</button></div><script>clicks=0;kept={audio:'English',subtitle:'Off'};
    b.onclick=()=>{clicks++;if(self.m?.isConnected)return m.remove();m=document.createElement('div');m.className='subtitleandaudio-menu';m.style='position:absolute;top:30px;right:0';
      for(const [k,l] of [['subtitle',['Off','Deutsch']],['audio',['English','Français [description audio]']]])for(const x of l){
        const e=document.createElement('label'),i=document.createElement('input');i.type='radio';i.name=k;i.checked=kept[k]===x;i.onchange=()=>kept[k]=x;e.append(i,x);m.append(e)}
      b.after(m)}</script>`,
  hls: `<script>class Stream{audioTracks=[{name:'English',lang:'en'},{lang:'fr'}];audioTrack=0;levels=[{height:360,width:640},{height:720,width:1280}];autoLevelEnabled=true;loadLevel=0;
    set nextLevel(x){this.loadLevel=x;this.autoLevelEnabled=x<0}attachMedia(){}}self.Hls=Stream</script>${video()}<script>h=new Hls;h.attachMedia(v)</script>`,
};
const server = http.createServer((q, r) => {
  const name = q.url.slice(1);
  if (name !== 'video.webm') {
    r.setHeader('content-type', 'text/html;charset=utf-8');
    return r.end('<!doctype html>' + (pages[name] ?? '').replace('PORT', server.address().port));
  }
  const data = fs.readFileSync(path.join(__dirname, name)), range = /bytes=(\d+)-(\d*)/.exec(q.headers.range ?? '');
  r.setHeader('content-type', 'video/webm');
  r.setHeader('accept-ranges', 'bytes');
  if (!range) return r.end(data);
  const from = +range[1], to = range[2] ? +range[2] : data.length - 1;
  r.writeHead(206, { 'content-range': `bytes ${from}-${to}/${data.length}` });
  r.end(data.subarray(from, to + 1));
});

// Whether the player is in the page, exactly over an element.
const covers = e => {
  const x = document.querySelector('lys-player')?.getBoundingClientRect(), y = e.getBoundingClientRect();
  return !!x && !e.matches(':popover-open') && ['left', 'top', 'width', 'height'].every(k => Math.abs(x[k] - y[k]) < 1.5);
};
let failed = 0;
// The emulated card of a machine without a screen loses its device as soon as any canvas of WebGPU shows. So what would
// show is drawn to a texture, which can also be read back.
const aside = () => {
  let device, target;
  const { configure } = GPUCanvasContext.prototype;
  GPUCanvasContext.prototype.configure = function (x) { device = x.device; target = null; return configure.call(this, x); };
  GPUCanvasContext.prototype.getCurrentTexture = function () {
    const { width, height } = this.canvas;
    if (target?.width !== width || target.height !== height) target = device.createTexture({ size: [width, height], format: navigator.gpu.getPreferredCanvasFormat(), usage: 16 | 1 });
    return target;
  };
  // Mean difference with the video, from 0 to 255, and whether it is the very same.
  self.compare = async () => {
    const { width, height } = target, row = Math.ceil(width * 4 / 256) * 256;
    const buffer = device.createBuffer({ size: row * height, usage: 1 | 8 }), encoder = device.createCommandEncoder();
    encoder.copyTextureToBuffer({ texture: target }, { buffer, bytesPerRow: row }, [width, height]);
    device.queue.submit([encoder.finish()]);
    await buffer.mapAsync(1);
    const mine = new Uint8Array(buffer.getMappedRange()), swap = navigator.gpu.getPreferredCanvasFormat().startsWith('bgra');
    const c = new OffscreenCanvas(width, height).getContext('2d');
    c.drawImage(v, 0, 0, width, height);
    const { data } = c.getImageData(0, 0, width, height);
    let sum = 0;
    for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) for (let k = 0; k < 3; k++)
      sum += Math.abs(mine[y * row + x * 4 + (swap ? 2 - k : k)] - data[(y * width + x) * 4 + k]);
    return sum / (width * height * 3);
  };
};
const tests = {
  async one(p, is) {
    await is('Lys is told of the video', () => told.at(-1) === 'nav-video1');
    await p.press();
    await is('it opens and fills the window', () => v.matches(':popover-open') && v.getBoundingClientRect().width === innerWidth);
    await p.keyboard.press(' ');
    await is('space pauses', () => v.paused);
    await p.mouse.click(500, 300);
    await is('a click plays', () => !v.paused);
    await p.evaluate(() => { document.title = 'Episode 2'; events = []; for (const n of ['play', 'pause']) v.addEventListener(n, () => events.push(n)); });
    await is('the title follows the site', () => document.querySelector('lys-player').shadowRoot.querySelector('.title').textContent === 'Episode 2');
    await p.mouse.dblclick(500, 300);
    await is('a double click fills the screen', () => !!document.fullscreenElement && v.matches(':popover-open'));
    await p.waitForTimeout(400);
    await is('and does not pause', () => !events.length);
    await p.keyboard.press('Escape');
    await is('escape leaves the full screen first', () => !document.fullscreenElement && v.matches(':popover-open'));
    await p.keyboard.press('Escape');
    await is('then closes', () => !document.querySelector('lys-player,[data-lys-player],[popover]'));
    await p.evaluate(() => { v.style.display = 'none'; });
    await is('Lys is told that the video went away', () => told.at(-1) === 'nav-video0');
    await p.evaluate(() => { v.style.display = ''; });
    await is('and that it came back', () => told.at(-1) === 'nav-video1');
  },
  async autoplay(p, is) {
    await p.press();
    await p.waitForFunction(() => v.currentTime > 1);
    await p.waitForTimeout(400);
    await p.evaluate(() => {
      self.faded = false;
      new MutationObserver(() => { if (document.querySelector('lys-player').shadowRoot.querySelector('.turn.on')) self.faded = true; })
        .observe(document.querySelector('lys-player').shadowRoot, { attributes: true, subtree: true });
      document.title = 'Episode 2';
      v.currentTime = 0;
    });
    await is('the next episode fades in', () => self.faded);
    await is('and its title is shown', () => document.querySelector('lys-player').shadowRoot.querySelector('.title').textContent === 'Episode 2');
    await is('then the picture comes back', () => !document.querySelector('lys-player').shadowRoot.querySelector('.turn.on') && !v.paused);
  },
  async touch(p, is) {
    const player = '(()=>document.querySelector("lys-player").shadowRoot.querySelector(".player"))()';
    const at = async part => { const { width, height } = await p.evaluate(() => ({ width: innerWidth, height: innerHeight })); await p.touchscreen.tap(width * part, height / 2); };
    await p.evaluate(() => { v.loop = false; });
    await p.touchscreen.tap(195, 100);
    await is('a finger on the video shows the button', () => !!document.querySelector('lys-player')?.shadowRoot.querySelector('.offer'));
    await p.locator('lys-player .offer').tap();
    await is('which fills the screen', () => !!document.fullscreenElement && v.matches(':popover-open') && !v.paused);
    await is('and Lys is told how to turn', () => told.includes('lys-wide1'));
    if (process.env.PICTURES) await p.screenshot({ path: process.env.PICTURES + '/touch.png' });
    await p.waitForTimeout(400);
    await at(.5);
    await is('a touch hides the buttons, and does not pause', `${player}.matches('.idle') && !v.paused`);
    await at(.5);
    await is('another one shows them', `!${player}.matches('.idle') && !v.paused`);
    await p.waitForTimeout(400);
    const before = await p.evaluate(() => v.currentTime);
    await at(.9); await at(.9);
    await is('two touches at the side jump', `v.currentTime > ${before} + 5`);
    await p.waitForTimeout(500);
    await at(.5); await at(.5);
    await is('two in the middle pause', () => v.paused);
    await p.evaluate(() => { v.currentTime = 0; return v.play(); });
    const finger = await p.context().newCDPSession(p);
    await finger.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 195, y: 400 }] });
    await is('a finger that stays goes faster', () => v.playbackRate === 2);
    await finger.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await is('until it leaves', () => v.playbackRate === 1);
    await p.evaluate(() => document.exitFullscreen());
    await is('the player goes with the full screen', () => !document.querySelector('lys-player,[data-lys-player],[popover]'));
  },
  async touchInside(p, is) {
    const player = '(()=>document.querySelector("lys-player[placed]").shadowRoot.querySelector(".player"))()';
    await p.evaluate(() => { v.muted = false; });
    await p.touchscreen.tap(195, 500);
    await p.replace(true);
    await is('it takes the place of the one of the site', () => !!document.querySelector('lys-player[placed]'));
    const at = await p.locator('#v').boundingBox();
    await p.touchscreen.tap(195, at.y + 80);
    await p.waitForTimeout(600);
    await is('the buttons stay after a touch', `!${player}.matches('.idle') && !v.paused`);
    if (process.env.PICTURES) await p.screenshot({ path: process.env.PICTURES + '/inside.png' });
    await p.locator('lys-player button[title="Full screen"]').tap();
    await is('one of them fills the screen', () => !!document.fullscreenElement && v.matches(':popover-open'));
  },
  async two(p, is) {
    await p.evaluate(() => w.play());
    await p.press();
    await p.keyboard.press('n');
    await is('next video', () => w.matches(':popover-open') && !w.paused && v.paused && !v.hasAttribute('data-lys-player'));
    await p.keyboard.press('Escape');
    await is('both are as before', () => !document.querySelector('lys-player,[data-lys-player],[popover]'));
  },
  async hiddenTrailer(p, is) {
    await p.press();
    await is('the film opens, not a hidden trailer', () => f.hasAttribute('data-lys-player') && !t.hasAttribute('data-lys-player'));
    await p.press();
    await is('and closes', () => !f.hasAttribute('data-lys-player'));
  },
  async smallAdvert(p, is) {
    await p.press();
    await is('the film opens, not a small advert', () => f.hasAttribute('data-lys-player') && !t.hasAttribute('data-lys-player'));
  },
  async largeBesideSmall(p, is) {
    await p.press();
    await is('the film opens, not a small frame', () => v.hasAttribute('data-lys-player') && !f.hasAttribute('data-lys-player'));
  },
  async nested(p, is) {
    await is('Lys is told of a video in frames', () => told?.at(-1) === 'nav-video1');
    await p.press();
    await is('a video in frames fills the window', () => f.getBoundingClientRect().width === innerWidth);
    await p.keyboard.press('Escape');
    await is('escape closes it', () => !f.hasAttribute('data-lys-player'));
    await p.evaluate(() => f.remove());
    await is('Lys is told that the frame went away', () => told.at(-1) === 'nav-video0');
  },
  async forbidden(p, is) {
    await p.press();
    await p.mouse.dblclick(500, 300);
    await is('full screen for a frame that may not', () => !!document.fullscreenElement);
  },
  async site(p, is) {
    await p.press();
    const shown = () => document.querySelector('lys-player').shadowRoot.querySelector('.subtitles');
    await is('subtitles of the site', `(${shown})().innerText === 'Hello there'`);
    await p.evaluate(() => { words.textContent = ''; });
    await is('they go away', `(${shown})().hidden`);
    await is('the button of the advert is in front', () => skip.matches(':popover-open'));
    const box = await p.locator('#skip').boundingBox();
    await p.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await is('and can be clicked', () => self.skipped && !v.paused && v.matches(':popover-open'));
  },
  async ownWords(p, is) {
    await p.press();
    await is('subtitles of an unknown player', () => document.querySelector('lys-player').shadowRoot.querySelector('.subtitles').innerText === 'Good morning');
  },
  async usual(p, is) {
    await p.mouse.click(900, 600);
    await is('Lys is asked once', () => told.filter(x => x === 'nav-replace').length === 1);
    await is('nothing changes before the answer', () => !document.querySelector('lys-player [popover]') && getComputedStyle(bar).visibility === 'visible' && !place.hasAttribute('data-lys-place'));
    await p.replace(true);
    await is('it takes the place of the player', `(${covers})(place)`);
    await is('whose controls hide', () => getComputedStyle(bar).visibility === 'hidden');
    await is('but not its subtitles, nor the page', () => getComputedStyle(words).visibility === 'visible' && getComputedStyle(below).visibility === 'visible');
    await p.evaluate(() => scrollTo(0, 120));
    await is('it scrolls with the page', `(${covers})(place)`);
    await p.evaluate(() => { scrollTo(0, 0); place.style.width = '600px'; });
    await is('and follows its size', `(${covers})(place)`);
    await p.mouse.click(300, 300);
    await is('a click pauses', () => v.paused);
    await is('and the site does not see it', () => clicks === 0);
    await p.keyboard.press('k');
    await is('keys work after a click', () => !v.paused);
    await p.mouse.dblclick(300, 300);
    await is('a double click fills the screen', () => !!document.fullscreenElement && v.matches(':popover-open'));
    await p.keyboard.press('Escape');
    await is('escape goes back to the page', () => !document.fullscreenElement && !v.matches(':popover-open'));
    await is('still in place', `(${covers})(place)`);
    await is('with the keys', () => document.querySelector('lys-player')?.shadowRoot.activeElement);
    await p.press();
    await is('the button of the address bar still fills the window', () => v.matches(':popover-open'));
    await p.keyboard.press('Escape');
    await is('and back', `!v.matches(':popover-open') && (${covers})(place)`);
    await p.evaluate(() => place.classList.add('ad-showing'));
    await is('an advert gets the player of the site', () => !document.querySelector('lys-player') && getComputedStyle(bar).visibility === 'visible');
    await p.evaluate(() => place.classList.remove('ad-showing'));
    await is('until it ends', `(${covers})(place)`);
    await p.mouse.move(300, 250);
    await p.locator('lys-player button[title="Back to the player of the site"]').click();
    await p.waitForTimeout(2500);
    await is('the user can go back to the player of the site', () => !document.querySelector('lys-player,[data-lys-place],[data-lys-veiled]') && getComputedStyle(bar).visibility === 'visible');
  },
  async unknown(p, is) {
    await p.replace(true);
    await is('it covers the video only', `(${covers})(v)`);
    await is('and hides the controls over it', () => !v.controls && getComputedStyle(bar).visibility === 'hidden');
    await is('not the rest', () => [title, below].every(x => getComputedStyle(x).visibility === 'visible'));
    await p.replace(false);
    await is('all is as before once refused', () => v.controls && getComputedStyle(bar).visibility === 'visible' && !document.querySelector('lys-player,[data-lys-place],[data-lys-veiled]'));
    await p.replace(true);
    await p.evaluate(() => { const x = v.cloneNode(); v.replaceWith(x); x.muted = false; x.controls = true; return x.play(); });
    await is('another video gets it too', `(${covers})(v)`);
  },
  async small(p, is) {
    await p.mouse.click(700, 600);
    await p.replace(true);
    await p.waitForTimeout(2300);
    await is('small videos are left alone', () => !told.includes('nav-replace') && !document.querySelector('[data-lys-place]'));
  },
  async previews(p, is) {
    const none = () => !document.querySelector('[data-lys-place]');
    await p.mouse.click(1050, 650);
    await p.waitForTimeout(2300);
    await is('Lys is not asked for a preview', () => !told.includes('nav-replace'));
    await p.replace(true);
    await is('and leaves it alone', none);
    await p.evaluate(() => { v.muted = w.muted = false; });
    await p.waitForTimeout(2300);
    await is('even with its sound', none);
    await p.evaluate(() => hero.insertAdjacentHTML('beforeend', '<div role=slider style="position:absolute;bottom:20px;left:20px;right:20px;height:6px"></div>'));
    await is('a player with a bar is replaced', `(${covers})(v)`);
  },
  async replacedFrame(p, is) {
    await p.frames()[1].locator('video').click();
    await is('Lys is asked for a video in a frame', () => told.includes('nav-replace'));
    await p.replace(true);
    const inside = await p.frames()[1].waitForFunction(`(${covers})(v)`, null, { timeout: 5000 }).then(() => true, () => false);
    await is('it takes its place in the frame', String(inside));
    await is('which stays where it is', () => f.getBoundingClientRect().width < innerWidth && !f.hasAttribute('data-lys-player'));
  },
  async anime(p, is, gpu) {
    if (!gpu) return console.log('skip anime: no WebGPU here');
    await p.replace(true);
    await is('Lys is asked for the choice of the site', () => told.includes('nav-anime'));
    await p.evaluate(() => dispatchEvent(new CustomEvent('lys-player-anime', { detail: { mode: 'off', graph: null } })));
    await p.mouse.click(300, 200);
    await p.evaluate(aside);
    const same = async mode => {
      await p.evaluate(() => v.pause());
      await p.waitForTimeout(700);
      const apart = await p.evaluate(() => compare());
      await is(`${mode} is the picture of the video, only sharper (${apart.toFixed(2)})`, String(apart > .05 && apart < 4));
      await p.evaluate(() => v.play());
    };
    await p.choose('fast', 'Fast');
    const drawn = () => {
      const c = document.querySelector('lys-player')?.shadowRoot.querySelector('canvas:not(.off)');
      return !!c && c.width === v.videoWidth * 2 && c.height === v.videoHeight * 2;
    };
    await is('the picture is twice as large', drawn);
    await is('over the video', () => {
      const [a, b] = [document.querySelector('lys-player').shadowRoot.querySelector('canvas'), v].map(e => e.getBoundingClientRect());
      return ['left', 'top', 'width', 'height'].every(k => Math.abs(a[k] - b[k]) < 1.5);
    });
    await same('fast');
    const clear = on => p.waitForFunction(on => getComputedStyle(v).opacity === (on ? '1' : '0'), on, { timeout: 5000 }).then(() => true, () => false);
    await is('only the drawn picture goes to the screen', String(await clear(false)));
    for (const mode of ['a', 'b', 'c']) {
      await p.choose(mode, `Mode ${mode.toUpperCase()}`);
      await is('mode ' + mode, drawn);
      await same(mode);
    }
    // The same textures go on, as making them anew holds up the screen.
    await p.evaluate(() => {
      const { createTexture, createComputePipelineAsync } = GPUDevice.prototype;
      self.made = 0;
      GPUDevice.prototype.createTexture = function (x) { if (x.format === 'rgba16float') made++; return createTexture.call(this, x); };
      GPUDevice.prototype.createComputePipelineAsync = function (x) { made++; return createComputePipelineAsync.call(this, x); };
    });
    await p.press();
    await is('it stays when the window is filled', drawn);
    await is('still alone', String(await clear(false)));
    await is('without a new start', () => made === 0);
    await p.setViewportSize({ width: 400, height: 300 });
    await is('it is not larger than it shows', () => document.querySelector('lys-player').shadowRoot.querySelector('canvas:not(.off)')?.width === 400);
    await p.setViewportSize({ width: 1100, height: 700 });
    await p.choose('off', 'Off');
    await is('and goes away', () => !document.querySelector('lys-player').shadowRoot.querySelector('canvas'));
    await is('the video shows again', String(await clear(true)));
  },
  async animeFrame(p, is, gpu) {
    if (!gpu) return;
    await p.frames()[1].evaluate(aside);
    await p.press();
    await is('Lys is asked by a frame', () => told.includes('nav-anime'));
    await p.anime('fast');
    const drawn = await p.frames()[1].waitForFunction(() => document.querySelector('lys-player')?.shadowRoot.querySelector('canvas:not(.off)')?.width === 640, null, { timeout: 15000 }).then(() => true, () => false);
    const state = await p.frames()[1].evaluate(async () => {
      const { shadowRoot: s } = document.querySelector('lys-player') || {}, c = s?.querySelector('canvas');
      return JSON.stringify([c && [c.width, c.className], s?.querySelector('.said').textContent, !!await navigator.gpu?.requestAdapter(), v.paused, v.currentTime, document.visibilityState]);
    });
    await is(`and the frame draws ${state}`, String(drawn));
    const apart = drawn && await p.frames()[1].evaluate(async () => { v.pause(); await new Promise(r => setTimeout(r, 700)); return compare(); });
    await is(`the picture of the video (${apart})`, String(apart > .05 && apart < 4));
  },
  async controls(p, is, gpu) {
    await p.press();
    const volume = await p.locator('lys-player .volume').boundingBox(), y = volume.y + volume.height / 2;
    await p.mouse.click(volume.x + volume.width * .7, y);
    await is('the volume changes', () => !v.muted && v.volume > .5 && v.volume < .9);
    await p.mouse.click(volume.x + 1, y);
    await is('down to nothing', () => v.muted && !v.volume);
    await p.locator('lys-player button[aria-label="Mute"]').click();
    await is('the button brings the sound back, as loud as before', () => !v.muted && v.volume > .5);
    await p.evaluate(() => v.pause());
    const seek = await p.locator('lys-player .seek').boundingBox(), at = seek.y + seek.height / 2;
    const part = await p.evaluate(() => v.currentTime / v.duration), x = seek.x + 7 + (seek.width - 14) * part;
    await p.mouse.move(x, at);
    await p.mouse.down();
    await p.mouse.move(x + 200, at, { steps: 4 });
    await p.mouse.move(x, at, { steps: 4 });
    await p.mouse.up();
    await p.evaluate(() => { v.currentTime = v.duration * .8; });
    await is('the bar goes on after it was moved and brought back', () => +document.querySelector('lys-player').shadowRoot.querySelector('.seek').value > 700);
    if (!gpu) return;
    // The question of the opening, and the choice of the user before its answer.
    await p.keyboard.press('a');
    await p.locator('lys-player .menu button', { hasText: 'Fast' }).click();
    await p.anime('off');
    await p.anime('fast');
    await is('a mode chosen before the first answer of Lys is kept', () => document.querySelector('lys-player').shadowRoot.querySelector('.anime').getAttribute('aria-pressed') === 'true');
  },
  async settings(p, is) {
    await p.press();
    await is('Lys is asked for the settings', () => told.includes('nav-look'));
    await p.look({ jump: 30, keep_speed: true, speed: 1.5, picture: 'crop', words_size: 150, words_box: false, time_left: true });
    await is('the speed chosen before comes back', () => v.playbackRate === 1.5);
    await is('the picture fills the window', () => getComputedStyle(v).objectFit === 'cover');
    await is('the subtitles follow', () => {
      const x = document.querySelector('lys-player').shadowRoot.querySelector('.subtitles');
      return x.classList.contains('bare') && x.style.getPropertyValue('--size') === '1.5';
    });
    await is('so does the time', () => document.querySelector('lys-player').shadowRoot.querySelector('.time').textContent.includes('−'));
    await p.evaluate(() => { v.pause(); v.currentTime = 0; });
    await p.locator('lys-player button[title="Forward 30 seconds"]').click();
    await is('and the button that skips', () => v.currentTime > 10);
    await p.look({ jump: 15 });
    await p.evaluate(() => { v.currentTime = 0; });
    await p.keyboard.press('ArrowRight');
    await is('so do the arrows', () => Math.abs(v.currentTime - 15) < .1);
    await p.locator('lys-player .seek').focus();
    await p.keyboard.press('ArrowLeft');
    await is('even on the bar', () => v.currentTime < .1);
    await p.look({ jump: 30 });
    const line = name => p.locator('lys-player .menu button', { hasText: name });
    await p.keyboard.press('s');
    await line('Skip length').click();
    await line('15 s').click();
    await is('a choice is given to Lys', () => told.at(-1) === 'nav-look{"jump":15}');
    await is('and goes back to the first menu', () => document.querySelector('lys-player').shadowRoot.activeElement.textContent === 'Skip length15 s');
    await line('Background behind subtitles').click();
    await is('a switch stays in its menu', () => told.at(-1) === 'nav-look{"words_box":true}' && document.querySelector('lys-player').shadowRoot.activeElement.getAttribute('aria-checked') === 'true');
    await line('Loop').click();
    await is('the video loops', () => v.loop);
    await p.keyboard.press('Escape');
    await p.keyboard.press('<');
    await is('a kept speed is given to Lys', () => v.playbackRate === 1.25 && told.at(-1) === 'nav-look{"speed":1.25}');
    await p.look({ jump: 'x', picture: 'none', words_size: 100 });
    await is('what makes no sense is left out', () => getComputedStyle(v).objectFit === 'cover' && document.querySelector('lys-player').shadowRoot.querySelector('.subtitles').style.getPropertyValue('--size') === '1');
    const seek = await p.locator('lys-player .seek').boundingBox();
    await p.mouse.move(seek.x + seek.width / 2, seek.y + seek.height / 2);
    await is('the time shows under the mouse', () => /^0:\d\d$/.test(document.querySelector('lys-player').shadowRoot.querySelector('.at:not([hidden])')?.textContent));
    await p.keyboard.press('Escape');
    await is('the video is as before', () => !document.querySelector('lys-player') && getComputedStyle(v).objectFit === 'contain' && !v.hasAttribute('data-lys-fills'));
  },
  async settingsFrame(p, is) {
    await p.press();
    await is('Lys is asked by a frame', () => told.includes('nav-look'));
    await p.look({ jump: 5 });
    const inside = check => p.frames()[1].waitForFunction(check, null, { timeout: 5000 }).then(() => true, () => false);
    await is('which gets the answer', String(await inside(() => document.querySelector('lys-player')?.shadowRoot.querySelector('button[title="Back 5 seconds"]'))));
    await p.frames()[1].locator('lys-player .time').click();
    await is('and gives the changes', () => told.at(-1) === 'nav-look{"time_left":true}');
  },
  // Its answers take longer than a picture lasts, which says nothing of how many pictures it can draw.
  async fastCard(p, is, gpu) {
    if (!gpu) return;
    await p.evaluate(aside);
    await p.evaluate(() => {
      // As many pictures as a film: the file has 5 for each second.
      v.playbackRate = 4;
      v.onended = () => v.play();
      GPUQueue.prototype.submit = () => {};
      GPUQueue.prototype.onSubmittedWorkDone = () => { self.drawn = (self.drawn || 0) + 1; return new Promise(r => setTimeout(r, 90)); };
    });
    await p.press();
    await p.choose('fast', 'Fast');
    await p.waitForFunction(() => self.drawn > 2, null, { timeout: 15000 });
    await p.evaluate(() => { drawn = 0; self.before = v.getVideoPlaybackQuality().totalVideoFrames; });
    await p.waitForTimeout(9000);
    const part = await p.evaluate(() => drawn / (v.getVideoPlaybackQuality().totalVideoFrames - before));
    await is('a card with late answers is not called slow', () => document.querySelector('lys-player').shadowRoot.querySelector('canvas:not(.off)'));
    await is(`and draws most pictures (${part.toFixed(2)})`, String(part > .6));
  },
  async slowCard(p, is, gpu) {
    if (!gpu) return;
    await p.evaluate(aside);
    await p.evaluate(() => {
      // As many pictures as a film: the file has 5 for each second.
      v.playbackRate = 4;
      v.onended = () => v.play();
      let last = Promise.resolve();
      GPUQueue.prototype.submit = () => {};
      GPUQueue.prototype.onSubmittedWorkDone = () => last = last.then(() => new Promise(r => setTimeout(r, 400)));
    });
    await p.press();
    await p.choose('fast', 'Fast');
    const told = await p.waitForFunction(() => document.querySelector('lys-player').shadowRoot.querySelector('.said').textContent.startsWith('Your graphics card is too slow'), null, { timeout: 20000 }).then(() => true, () => false);
    await is('a card that cannot follow is told of', String(told));
    await is('and left alone', () => !document.querySelector('lys-player').shadowRoot.querySelector('canvas'));
    await is('and the video goes on', () => !v.paused);
  },
  async protectedVideo(p, is, gpu) {
    if (!gpu) return;
    const protect = () => navigator.requestMediaKeySystemAccess('org.w3.clearkey', [{ videoCapabilities: [{ contentType: 'video/webm; codecs="vp8"' }] }])
      .then(x => x.createMediaKeys()).then(k => v.setMediaKeys(k));
    const says = () => {
      const x = document.querySelector('lys-player').shadowRoot;
      return !x.querySelector('canvas') && x.querySelector('.menu').hidden && x.querySelector('.said').textContent.startsWith('Protected by the site');
    };
    const silent = () => {
      const x = document.querySelector('lys-player').shadowRoot;
      return !x.querySelector('canvas') && !x.querySelector('.said').textContent;
    };
    await p.press();
    // The choice made before on the site.
    await p.evaluate(protect);
    await p.anime('fast');
    await p.waitForTimeout(600);
    await is('no picture is put over a protected video, without a word', silent);
    await p.keyboard.press('Escape');
    await p.press();
    await p.keyboard.press('a');
    await is('and the button says why', says);
    await is('it still plays', () => !v.paused);
  },
  async forbiddenVideo(p, is, gpu) {
    if (!gpu) return;
    await p.press();
    // The choice made before on the site.
    await p.anime('fast');
    await p.waitForTimeout(600);
    await is('a video that may not be read is left alone, without a word', () => {
      const x = document.querySelector('lys-player').shadowRoot;
      return !x.querySelector('canvas') && !x.querySelector('.said').textContent;
    });
    await p.choose('fast', 'Fast');
    await is('and says so once Anime4K is chosen', () => {
      const x = document.querySelector('lys-player').shadowRoot;
      return !x.querySelector('canvas') && x.querySelector('.said').textContent === 'This video cannot be improved';
    });
    await is('and still plays', () => !v.paused);
  },
  async hls(p, is) {
    await p.press();
    await p.keyboard.press('q');
    await is('choices of quality', () => [...document.querySelector('lys-player').shadowRoot.querySelectorAll('.menu button')].slice(1).map(x => x.textContent).join() === '720p,360p');
    await p.locator('lys-player .menu button', { hasText: '720p' }).click();
    await is('the stream changes', () => h.loadLevel === 1);
    await p.keyboard.press('c');
    await p.locator('lys-player .menu button').nth(1).click();
    await is('so does its language', () => h.audioTrack === 1);
  },
  async netflix(p, is) {
    await p.press();
    await p.keyboard.press('c');
    await is('languages and subtitles', () => [...document.querySelector('lys-player').shadowRoot.querySelectorAll('.menu>*')].map(x => x.textContent).join() === 'Audio language,English,Français,Subtitles,None,Français (CC)');
    await p.locator('lys-player .menu button', { hasText: /^Français$/ }).click();
    await is('the sound changes', () => now[0] === spoken[1]);
    await p.keyboard.press('c');
    await p.locator('lys-player .menu button', { hasText: '(CC)' }).click();
    await is('and the subtitles', () => now[1] === written[1]);
    await p.keyboard.press('c');
    await p.locator('lys-player .menu button', { hasText: 'None' }).click();
    await is('which go away', () => now[1] === written[0]);
    await p.evaluate(() => { v.pause(); v.currentTime = 1; });
    await p.keyboard.press('ArrowRight');
    await is('its own player moves the film', () => made.length === 1 && made[0] >= 1000 && Math.abs(v.currentTime - 1) < .1);
  },
  async ownMenu(p, is) {
    await p.press();
    await p.keyboard.press('c');
    await is('the menu of the site is read', () => [...document.querySelector('lys-player').shadowRoot.querySelectorAll('.menu>*')].map(x => x.textContent).join() === 'Audio language,English,Français [description audio],Subtitles,Off,Deutsch');
    await is('and closed', () => !m.isConnected && clicks === 2);
    await p.locator('lys-player .menu button', { hasText: 'Français' }).click();
    await is('a choice is given to the site', () => kept.audio.startsWith('Français') && kept.subtitle === 'Off' && !m.isConnected);
    await p.keyboard.press('c');
    await is('and shows', () => document.querySelector('lys-player').shadowRoot.querySelector('.menu [aria-checked=true]')?.textContent.startsWith('Français'));
  },
  async noLanguage(p, is) {
    await p.press();
    await p.keyboard.press('c');
    await is('says that there is no other language', () => document.querySelector('lys-player').shadowRoot.querySelector('.said').textContent === 'This site offers no other language');
  },
};
(async () => {
  await new Promise(r => server.listen(0, r));
  const browser = await chromium.launch({
    ...process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' },
    // The graphics card of a test machine is a program.
    args: ['--autoplay-policy=no-user-gesture-required', '--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader',
      '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--use-angle=vulkan', '--ignore-gpu-blocklist'],
  });
  const run = async ([name, test]) => {
    const phone = name.startsWith('touch');
    const p = await browser.newPage(phone ? { viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 } : { viewport: { width: 1100, height: 700 } });
    const say = (ok, what) => { console.log(ok ? 'ok  ' : 'FAIL', `${name}: ${what}`); if (!ok) failed++; };
    p.on('pageerror', e => say(false, e.message));
    p.replace = on => p.evaluate(on => { dispatchEvent(new CustomEvent('lys-player-replace', { detail: on })); }, on);
    p.look = look => p.evaluate(look => { dispatchEvent(new CustomEvent('lys-player-look', { detail: look })); }, look);
    // The answer of Lys to the last question.
    p.anime = mode => p.evaluate(([mode, graph]) => {
      dispatchEvent(new CustomEvent('lys-player-anime', { detail: { mode, graph } }));
    }, [mode, mode === 'off' ? null : JSON.parse(fs.readFileSync(`${root}/assets/anime4k/${mode}.json`))]);
    // The choice of the user, then the answer.
    p.choose = async (mode, name) => {
      await p.keyboard.press('a');
      await p.locator('lys-player .menu button', { hasText: name }).click();
      await p.waitForFunction(mode => told.at(-1) === 'nav-anime' + mode, mode);
      await p.anime(mode);
    };
    p.press = async () => {
      await p.evaluate(() => new Promise(r => dispatchEvent(new CustomEvent('lys-player', { detail: r }))));
      await p.waitForTimeout(400);
    };
    try {
      await p.addInitScript(phone ? touchScript : script);
      await p.goto(`http://127.0.0.1:${server.address().port}/${name}`);
      for (const f of p.frames()) await f.waitForFunction(() => [...document.querySelectorAll('video[autoplay]')].every(v => v.currentTime > 0));
      // Without a sound, a short video is only a preview.
      if (['usual', 'replacedFrame'].includes(name)) for (const f of p.frames()) await f.evaluate(() => document.querySelectorAll('video').forEach(v => v.muted = false));
      await p.waitForTimeout(500);
      // Fewer pictures to draw. Lys gives up on a card that is too slow, as this one can be.
      if (name.startsWith('anime')) for (const f of p.frames()) await f.evaluate(() => document.querySelectorAll('video').forEach(v => v.playbackRate = .25));
      const gpu = await p.evaluate(async () => !!await navigator.gpu?.requestAdapter());
      await test(p, async (what, check) => say(await p.waitForFunction(check, null, { timeout: name.startsWith('anime') ? 15000 : 5000 }).then(() => true, () => false), what), gpu);
    } catch (e) { say(false, e.message); }
    await p.close();
  };
  // Two at a time: only one page has the focus of the browser, but each one believes that it does.
  const left = Object.entries(tests).filter(([name]) => process.argv.length < 3 || process.argv.includes(name));
  // Those that draw go alone, as the processor does the work of the card.
  const draws = left.filter(([name]) => name.startsWith('anime')), others = left.filter(x => !draws.includes(x));
  await Promise.all([0, 1].map(async () => { while (others.length) await run(others.shift()); }));
  for (const x of draws) await run(x);
  await browser.close();
  console.log(failed ? `${failed} failed` : 'All passed');
  process.exit(failed ? 1 : 0);
})();
