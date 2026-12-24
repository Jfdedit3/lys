// Tests pages/player.js in a browser: `npm install --no-save playwright-core` then `node tests/player/test.js`.
// `CHROME` can hold the path of the browser, and Google Chrome is used otherwise.
const { chromium } = require('playwright-core');
const fs = require('fs'), http = require('http'), path = require('path');
const root = path.join(__dirname, '../..');
const texts = { ...JSON.parse(fs.readFileSync(root + '/locales/en.json')), offer: true };
// As `script` and `player_script` do in Lys. The shadow roots are open here, to look inside.
const source = fs.readFileSync(root + '/pages/player.js', 'utf8').replaceAll("mode:'closed'", "mode:'open'");
const script = `if(self===top)(self.chrome??={}).webview={postMessage:m=>(self.told??=[]).push(m)};
  ${source.slice(source.indexOf('\n(') + 1).trim()}(${JSON.stringify(texts)})`;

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
  small: `<video id=v src=/video.webm autoplay muted width=240 height=135></video>`,
  replacedFrame: `<h1 id=title>Title</h1>${frame('one')}`,
  hls: `<script>class Stream{levels=[{height:360,width:640},{height:720,width:1280}];autoLevelEnabled=true;loadLevel=0;
    set nextLevel(x){this.loadLevel=x;this.autoLevelEnabled=x<0}attachMedia(){}}self.Hls=Stream</script>${video()}<script>h=new Hls;h.attachMedia(v)</script>`,
};
const server = http.createServer((q, r) => {
  const name = q.url.slice(1);
  if (name !== 'video.webm') {
    r.setHeader('content-type', 'text/html');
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
    await p.evaluate(() => { const x = v.cloneNode(); v.replaceWith(x); x.muted = true; return x.play(); });
    await is('another video gets it too', `(${covers})(v)`);
  },
  async small(p, is) {
    await p.mouse.click(700, 600);
    await p.replace(true);
    await p.waitForTimeout(2300);
    await is('small videos are left alone', () => !told.includes('nav-replace') && !document.querySelector('[data-lys-place]'));
  },
  async replacedFrame(p, is) {
    await p.frames()[1].locator('video').click();
    await is('Lys is asked for a video in a frame', () => told.includes('nav-replace'));
    await p.replace(true);
    const inside = await p.frames()[1].waitForFunction(`(${covers})(v)`, null, { timeout: 5000 }).then(() => true, () => false);
    await is('it takes its place in the frame', String(inside));
    await is('which stays where it is', () => f.getBoundingClientRect().width < innerWidth && !f.hasAttribute('data-lys-player'));
  },
  async hls(p, is) {
    await p.press();
    await p.keyboard.press('q');
    await is('choices of quality', () => [...document.querySelector('lys-player').shadowRoot.querySelectorAll('.menu button')].slice(1).map(x => x.textContent).join() === '720p,360p');
    await p.locator('lys-player .menu button', { hasText: '720p' }).click();
    await is('the stream changes', () => h.loadLevel === 1);
  },
};
(async () => {
  await new Promise(r => server.listen(0, r));
  const browser = await chromium.launch({
    ...process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' },
    args: ['--autoplay-policy=no-user-gesture-required'],
  });
  const run = async ([name, test]) => {
    const p = await browser.newPage({ viewport: { width: 1100, height: 700 } });
    const say = (ok, what) => { console.log(ok ? 'ok  ' : 'FAIL', `${name}: ${what}`); if (!ok) failed++; };
    p.on('pageerror', e => say(false, e.message));
    p.replace = on => p.evaluate(on => { dispatchEvent(new CustomEvent('lys-player-replace', { detail: on })); }, on);
    p.press = async () => {
      await p.evaluate(() => new Promise(r => dispatchEvent(new CustomEvent('lys-player', { detail: r }))));
      await p.waitForTimeout(400);
    };
    try {
      await p.addInitScript(script);
      await p.goto(`http://127.0.0.1:${server.address().port}/${name}`);
      for (const f of p.frames()) await f.waitForFunction(() => [...document.querySelectorAll('video[autoplay]')].every(v => v.currentTime > 0));
      await p.waitForTimeout(500);
      await test(p, async (what, check) => say(await p.waitForFunction(check, null, { timeout: 5000 }).then(() => true, () => false), what));
    } catch (e) { say(false, e.message); }
    await p.close();
  };
  // Two at a time: only one page has the focus of the browser, but each one believes that it does.
  const left = Object.entries(tests);
  await Promise.all([0, 1].map(async () => { while (left.length) await run(left.shift()); }));
  await browser.close();
  console.log(failed ? `${failed} failed` : 'All passed');
  process.exit(failed ? 1 : 0);
})();
