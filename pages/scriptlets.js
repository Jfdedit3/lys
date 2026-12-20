/* Small scripts that filter lists ask for by name, to stop what cannot be stopped by blocking a request.
   Each part starts with a line of slashes: its name, the other names that lists use, and `trusted` when only
   lists that Lys trusts may ask for it. The parts that end with `.fn` are added before the others. */

/// lib.fn
function lys() {
  if (lys.kit) return lys.kit;
  const apply = Reflect.apply, fakes = new WeakMap, source = Function.prototype.toString;
  // What replaces a function of the page must look like the original.
  const fake = (made, original) => { fakes.set(made, original); return made };
  Function.prototype.toString = fake(new Proxy(source, { apply: (f, self, a) => apply(f, fakes.get(self) || self, a) }), source);
  const pattern = text => {
    const not = text.startsWith('!'), body = not ? text.slice(1) : text;
    const re = /^\/(.+)\/([a-z]*)$/s.exec(body);
    const test = !body ? () => true : re ? (r => s => r.test(s))(new RegExp(re[1], re[2].replace(/[gy]/g, ''))) : s => s.includes(body);
    return s => test(String(s)) !== not;
  };
  const plain = text => {
    const re = /^\/(.+)\/([a-z]*)$/s.exec(text);
    return re ? new RegExp(re[1], re[2]) : text;
  };
  /* Names and values after the fixed arguments, such as `propsToMatch, /player`. */
  const options = list => Object.fromEntries(Array.from({ length: list.length >> 1 }, (_, i) => [list[2 * i], list[2 * i + 1]]));
  const owner = chain => {
    const names = chain.split('.'), last = names.pop();
    let o = self;
    for (const n of names) { o = o?.[n]; if (o == null || typeof o !== 'object' && typeof o !== 'function') return [] }
    return [o, last];
  };
  const replace = (chain, handler) => {
    const [o, name] = owner(chain), original = o?.[name];
    if (typeof original === 'function') o[name] = fake(new Proxy(original, handler), original);
  };
  /* Calls `then` with the object that holds the last name, as soon as the page has made it. */
  const reach = (o, names, then) => {
    const [name, ...rest] = names;
    if (!rest.length) return then(o, name);
    const inside = v => { if (v && (typeof v === 'object' || typeof v === 'function')) reach(v, rest, then) };
    let value = o[name];
    if (value != null) return inside(value);
    const d = Object.getOwnPropertyDescriptor(o, name);
    if (d?.set) {
      // Another rule already waits for the same object.
      const { set, get } = d;
      Object.defineProperty(o, name, { configurable: true, enumerable: true, get, set: v => { set(v); inside(v) } });
      return;
    }
    if (d && !d.configurable) return;
    Object.defineProperty(o, name, { configurable: true, enumerable: true, get: () => value, set: v => { value = v; inside(v) } });
  };
  const stop = () => {
    const key = 'e' + Math.random().toString(36).slice(2), error = new ReferenceError(key);
    addEventListener('error', e => { if (e.error === error || String(e.message).includes(key)) { e.preventDefault(); e.stopImmediatePropagation() } }, true);
    return () => { throw error };
  };
  const constant = text => {
    const known = { undefined: undefined, false: false, true: true, null: null, "''": '', '': '', yes: 'yes', no: 'no',
      '[]': [], '{}': {}, emptyArr: [], emptyObj: {}, noopFunc: () => {}, trueFunc: () => true, falseFunc: () => false,
      throwFunc: () => { throw '' }, noopCallbackFunc: () => () => {}, noopPromiseResolve: () => Promise.resolve(new Response),
      noopPromiseReject: () => Promise.reject() };
    if (Object.hasOwn(known, text)) return [known[text]];
    return text !== '' && Math.abs(+text) <= 0x7fff ? [+text] : null;
  };
  const trusted = text => {
    if (text.startsWith('{') && text.endsWith('}')) { try { return [JSON.parse(text).value] } catch {} }
    return constant(text) || (Number.isFinite(+text) ? [+text] : [text]);
  };
  const ready = (then, when = '') => {
    if (/asap/.test(when) || document.readyState === 'complete' || document.readyState === 'interactive' && when !== 'complete') return then();
    if (when === 'complete') addEventListener('load', then, { once: true });
    else document.addEventListener('DOMContentLoaded', then, { once: true });
  };
  const watch = (then, options) => {
    let due = false;
    const run = () => { due = false; then() };
    const o = new MutationObserver(() => { if (!due) { due = true; setTimeout(run, 30) } });
    o.observe(document, { subtree: true, childList: true, ...options });
    return o;
  };
  /* Paths such as `a.b.[].c`, where `[]` is every entry of a list, `*` every value and `[-]` removes the entry itself. */
  const walk = (o, names, act, parent) => {
    if (!names.length) return act(parent);
    if (o === null || typeof o !== 'object') return false;
    const [name, ...rest] = names;
    if (name === '[-]') {
      if (!Array.isArray(o)) return false;
      let found = false;
      for (let i = o.length - 1; i >= 0; i--) if (walk(o[i], rest, () => true)) { found = true; act([o, i]) }
      return found;
    }
    if (name === '[]' || name === '{}' || name === '*') return Object.keys(o).map(k => walk(o[k], rest, act, [o, k])).some(Boolean);
    return Object.hasOwn(o, name) && walk(o[name], rest, act, [o, name]);
  };
  const paths = text => text.split(/\s+/).filter(Boolean).map(p => p.split('.'));
  const prune = (o, remove, needed) => {
    if (o === null || typeof o !== 'object') return false;
    if (needed && !paths(needed).every(p => walk(o, p, () => true))) return false;
    let done = false;
    for (const p of paths(remove)) {
      walk(o, p, ([from, key]) => { if (Array.isArray(from)) from.splice(key, 1); else delete from[key]; return done = true });
    }
    return done;
  };
  /* Conditions on a request, such as `url:/ads/ method:POST`. Without a name, the text is for the address. */
  const wanted = text => {
    const parts = (text || '').trim().split(/\s+(?=[a-z]+:)/i).filter(Boolean).map(p => {
      const m = /^(url|method|body|mode|credentials|referrer|type|cache|headers):(.*)$/s.exec(p);
      return m ? [m[1], pattern(m[2])] : ['url', pattern(p)];
    });
    return r => parts.every(([k, test]) => test(r[k] ?? ''));
  };
  const request = a => {
    const [x, o] = a, base = x instanceof Request ? x : {}, r = { method: 'GET', url: base.url || String(x), body: typeof o?.body === 'string' ? o.body : '' };
    for (const k of ['method', 'mode', 'credentials', 'referrer', 'cache']) if ((o?.[k] ?? base[k]) != null) r[k] = o?.[k] ?? base[k];
    return r;
  };
  const answers = (conditions, change) => {
    const test = wanted(conditions);
    replace('fetch', { apply(f, me, a) {
      const answer = apply(f, me, a);
      let r;
      try { r = request(a) } catch { return answer }
      if (!test(r)) return answer;
      return answer.then(old => old.clone().text().then(text => {
        const changed = change(text);
        if (changed === text) return old;
        const made = new Response(changed, { status: old.status, statusText: old.statusText, headers: old.headers });
        for (const k of ['ok', 'redirected', 'type', 'url']) Object.defineProperty(made, k, { value: old[k] });
        return made;
      }).catch(() => old));
    } });
  };
  const calls = (conditions, change) => {
    const test = wanted(conditions), proto = XMLHttpRequest.prototype, seen = new WeakMap;
    replace('XMLHttpRequest.prototype.open', { apply(f, me, a) {
      if (test({ method: a[0], url: String(a[1]) })) seen.set(me, null); else seen.delete(me);
      return apply(f, me, a);
    } });
    for (const key of ['response', 'responseText']) {
      const d = Object.getOwnPropertyDescriptor(proto, key);
      Object.defineProperty(proto, key, { ...d, get: fake(function () {
        const value = apply(d.get, this, []);
        if (!seen.has(this) || this.readyState !== 4 || value == null) return value;
        const kept = seen.get(this);
        if (kept && kept.key === key) return kept.value;
        let changed = value;
        try {
          if (typeof value === 'string') changed = change(value);
          else if (this.responseType === 'json') changed = JSON.parse(change(JSON.stringify(value)));
        } catch {}
        seen.set(this, { key, value: changed });
        return changed;
      }, d.get) });
    }
  };
  const pruned = (remove, needed) => text => {
    try { const o = JSON.parse(text); return prune(o, remove, needed) ? JSON.stringify(o) : text } catch { return text }
  };
  const replaced = (from, to) => {
    const re = from === '*' ? /^[\s\S]*$/ : plain(from);
    return text => typeof re === 'string' ? text.replaceAll(re, () => to) : text.replace(re, to);
  };
  return lys.kit = { apply, fake, pattern, plain, options, owner, replace, reach, stop, constant, trusted, ready, watch, prune, wanted, request, answers, calls, pruned, replaced };
}

/// set-constant set
function setConstant(chain = '', value = '', ...more) {
  const { reach, constant, pattern, options } = lys(), found = constant(value), o = options(more);
  if (!chain || !found) return;
  const [v] = found, stack = o.stack && pattern(o.stack);
  reach(self, chain.split('.'), (holder, name) => {
    const d = Object.getOwnPropertyDescriptor(holder, name);
    if (d && !d.configurable) { if (d.writable) holder[name] = v; return }
    const before = holder[name];
    if (before != null && v != null && typeof before !== typeof v) return;
    let current = before;
    Object.defineProperty(holder, name, { configurable: true, enumerable: true, get: () => !stack || stack(new Error().stack) ? v : current, set: x => { current = x } });
  });
}

/// trusted-set-constant trusted-set trusted
function trustedSetConstant(chain = '', value = '') {
  const { reach, trusted } = lys(), [v] = trusted(value);
  reach(self, chain.split('.'), (holder, name) => {
    try { Object.defineProperty(holder, name, { configurable: true, enumerable: true, get: () => v, set: () => {} }) } catch {}
  });
}

/// abort-on-property-read aopr
function abortOnRead(chain = '') {
  const { reach, stop } = lys(), fail = stop();
  reach(self, chain.split('.'), (holder, name) => {
    const d = Object.getOwnPropertyDescriptor(holder, name);
    if (!d || d.configurable) Object.defineProperty(holder, name, { configurable: true, get: fail, set: () => {} });
  });
}

/// abort-on-property-write aopw
function abortOnWrite(chain = '') {
  const { reach, stop } = lys(), fail = stop();
  reach(self, chain.split('.'), (holder, name) => {
    delete holder[name];
    Object.defineProperty(holder, name, { configurable: true, get: () => undefined, set: fail });
  });
}

/// abort-current-script acs abort-current-inline-script acis
function abortScript(chain = '', needle = '', context = '') {
  const { reach, stop, pattern } = lys(), fail = stop(), test = pattern(needle), from = pattern(context), own = document.currentScript;
  const check = () => {
    const s = document.currentScript;
    if (!(s instanceof HTMLScriptElement) || s === own || context && !from(s.src)) return;
    let text = s.textContent;
    if (!text.trim() && /^data:/.test(s.src)) try { text = decodeURIComponent(s.src.slice(s.src.indexOf(',') + 1)) } catch {}
    if (test(text)) fail();
  };
  reach(self, chain.split('.'), (holder, name) => {
    const d = Object.getOwnPropertyDescriptor(holder, name);
    if (d && !d.configurable) return;
    let value = holder[name];
    Object.defineProperty(holder, name, { configurable: true, enumerable: true,
      get() { check(); return d?.get ? d.get.call(this) : value },
      set(v) { check(); if (d?.set) d.set.call(this, v); else value = v } });
  });
}

/// abort-on-stack-trace aost
function abortOnStack(chain = '', needle = '') {
  const { reach, stop, pattern } = lys(), fail = stop(), test = pattern(needle);
  const check = () => { if (test(new Error().stack.split('\n').slice(3).join('\n'))) fail() };
  reach(self, chain.split('.'), (holder, name) => {
    let value = holder[name];
    const d = Object.getOwnPropertyDescriptor(holder, name);
    if (!d || d.configurable) Object.defineProperty(holder, name, { configurable: true, get() { check(); return value }, set(v) { check(); value = v } });
  });
}

/// addEventListener-defuser aeld prevent-addEventListener
function preventListener(type = '', needle = '', ...more) {
  const { replace, apply, pattern, options } = lys(), kind = pattern(type), code = pattern(needle), o = options(more);
  const onto = me => !o.elements || (o.elements === 'window' ? me === self : o.elements === 'document' ? me === document : me instanceof Element && me.matches(o.elements));
  replace('EventTarget.prototype.addEventListener', { apply(f, me, a) {
    try {
      const handler = a[1], text = typeof handler === 'function' ? Function.prototype.toString.call(handler) : typeof handler?.handleEvent === 'function' ? String(handler.handleEvent) : '';
      if ((type || needle) && kind(a[0]) && code(text) && onto(me ?? self)) return;
    } catch {}
    return apply(f, me, a);
  } });
}

/// timers.fn
function lysTimer(name, needle, delay) {
  const { replace, apply, pattern } = lys(), code = pattern(needle), not = delay.startsWith('!'), wait = delay.replace('!', '');
  if (!needle && !delay) return;
  replace(name, { apply(f, me, a) {
    if (code(a[0]) && (wait === '' || (+(a[1] ?? 0) === +wait) !== not)) a = [() => {}, ...a.slice(1)];
    return apply(f, me, a);
  } });
}
function lysFaster(name, needle, delay, factor) {
  const { replace, apply, pattern } = lys(), code = pattern(needle), by = Math.min(Math.max(+factor || .05, .001), 50);
  replace(name, { apply(f, me, a) {
    if ((delay === '*' || +a[1] === (+delay || 1000)) && code(a[0])) a = [a[0], a[1] * by, ...a.slice(2)];
    return apply(f, me, a);
  } });
}

/// no-setTimeout-if nostif prevent-setTimeout setTimeout-defuser
function preventTimeout(needle = '', delay = '') { lysTimer('setTimeout', needle, delay) }

/// no-setInterval-if nosiif prevent-setInterval setInterval-defuser
function preventInterval(needle = '', delay = '') { lysTimer('setInterval', needle, delay) }

/// adjust-setTimeout nano-setTimeout-booster nano-stb
function fasterTimeout(needle = '', delay = '', factor = '') { lysFaster('setTimeout', needle, delay, factor) }

/// adjust-setInterval nano-setInterval-booster nano-sib
function fasterInterval(needle = '', delay = '', factor = '') { lysFaster('setInterval', needle, delay, factor) }

/// no-requestAnimationFrame-if norafif prevent-requestAnimationFrame
function preventFrame(needle = '') {
  const { replace, apply, pattern } = lys(), code = pattern(needle);
  if (needle) replace('requestAnimationFrame', { apply: (f, me, a) => apply(f, me, code(a[0]) ? [() => {}] : a) });
}

/// no-fetch-if prevent-fetch trusted-prevent-fetch
function preventFetch(conditions = '', body = '', type = '') {
  const { replace, apply, wanted, request } = lys(), test = wanted(conditions);
  if (!conditions) return;
  const text = body === 'emptyObj' ? '{}' : body === 'emptyArr' ? '[]' : body === 'true' ? 'true' : '';
  replace('fetch', { apply(f, me, a) {
    let r;
    try { r = request(a) } catch { return apply(f, me, a) }
    if (!test(r)) return apply(f, me, a);
    const made = new Response(text, { status: 200, statusText: 'OK' });
    Object.defineProperties(made, { url: { value: r.url }, type: { value: type || 'basic' } });
    return Promise.resolve(made);
  } });
}

/// no-xhr-if prevent-xhr trusted-prevent-xhr
function preventCall(conditions = '', body = '') {
  const { fake, wanted } = lys(), test = wanted(conditions), Original = XMLHttpRequest;
  if (!conditions) return;
  const text = body === 'emptyObj' ? '{}' : body === 'emptyArr' ? '[]' : body === 'true' ? Math.random().toString(36).slice(2) : '';
  class Quiet extends Original {
    #stopped = null;
    open(method, url, ...rest) {
      this.#stopped = test({ method, url: String(url) }) ? String(url) : null;
      return super.open(method, url, ...rest);
    }
    send(...a) {
      if (this.#stopped === null) return super.send(...a);
      const json = this.responseType === 'json', value = json ? JSON.parse(text || 'null') : text;
      const own = { readyState: 4, status: 200, statusText: 'OK', response: value, responseText: json ? '' : text, responseURL: new URL(this.#stopped, location.href).href };
      for (const [k, v] of Object.entries(own)) Object.defineProperty(this, k, { configurable: true, value: v });
      queueMicrotask(() => { for (const e of ['readystatechange', 'load', 'loadend']) this.dispatchEvent(e === 'readystatechange' ? new Event(e) : new ProgressEvent(e)) });
    }
    getResponseHeader(name) { return this.#stopped === null ? super.getResponseHeader(name) : null }
    getAllResponseHeaders() { return this.#stopped === null ? super.getAllResponseHeaders() : '' }
  }
  self.XMLHttpRequest = fake(Quiet, Original);
}

/// json-prune
function jsonPrune(remove = '', needed = '', stack = '') {
  const { replace, apply, prune, pattern } = lys(), from = pattern(stack);
  replace('JSON.parse', { apply(f, me, a) {
    const o = apply(f, me, a);
    try { if (!stack || from(new Error().stack)) prune(o, remove, needed) } catch {}
    return o;
  } });
  replace('Response.prototype.json', { apply: (f, me, a) => apply(f, me, a).then(o => { try { prune(o, remove, needed) } catch {} return o }) });
}

/// json-prune-fetch-response
function jsonPruneFetch(remove = '', needed = '', ...more) {
  const { answers, pruned, options } = lys();
  answers(options(more).propsToMatch, pruned(remove, needed));
}

/// json-prune-xhr-response
function jsonPruneCall(remove = '', needed = '', ...more) {
  const { calls, pruned, options } = lys();
  calls(options(more).propsToMatch, pruned(remove, needed));
}

/// trusted-replace-fetch-response trusted-rpfr trusted
function replaceInFetch(from = '', to = '', conditions = '') {
  const { answers, replaced } = lys();
  if (from) answers(conditions, replaced(from, to));
}

/// trusted-replace-xhr-response trusted
function replaceInCall(from = '', to = '', conditions = '') {
  const { calls, replaced } = lys();
  if (from) calls(conditions, replaced(from, to));
}

/// trusted-replace-argument trusted
function replaceArgument(chain = '', place = '', value = '', ...more) {
  const { replace, apply, trusted, pattern, options, replaced } = lys(), o = options(more), test = o.condition && pattern(o.condition);
  const swap = /^repl:\/(.+)\/(.*)\/([a-z]*)$/s.exec(value);
  const change = swap ? v => replaced(`/${swap[1]}/${swap[3]}`, swap[2])(String(v)) : () => trusted(value)[0];
  const changed = (me, a) => {
    const old = place === 'this' ? me : a.at(+place);
    let fits = true;
    if (test) try { fits = test(typeof old === 'string' || typeof old === 'function' ? old : JSON.stringify(old)) } catch { fits = false }
    if (!fits) return [me, a];
    if (place === 'this') return [change(old), a];
    a = [...a]; a[+place < 0 ? a.length + +place : +place] = change(old);
    return [me, a];
  };
  replace(chain, { apply: (f, me, a) => apply(f, ...changed(me, a)), construct: (f, a) => Reflect.construct(f, changed(null, a)[1]) });
}

/// trusted-suppress-native-method trusted
function suppressMethod(chain = '', signature = '', how = 'prevent', stack = '') {
  const { replace, apply, pattern, stop } = lys(), fail = stop(), from = pattern(stack);
  const written = v => typeof v === 'string' || typeof v === 'function' ? v : JSON.stringify(v);
  const part = s => { const test = pattern(s.replace(/^"(.*)"$/, '$1')); return v => { try { return test(written(v)) } catch { return false } } };
  const tests = signature.split(/\s*\|\s*/).map(s => s === '' ? () => true : part(s));
  replace(chain, { apply(f, me, a) {
    if (how === 'debug' || !tests.every((t, i) => t(a[i])) || stack && !from(new Error().stack)) return apply(f, me, a);
    if (how === 'abort') fail();
  } });
}

/// trusted-prevent-dom-bypass trusted
function preventBypass(chain = '', target = '') {
  const { replace, apply, owner } = lys();
  // A page can take a clean copy of a function from a new frame. The frame gets the one of this page.
  replace(chain, { apply(f, me, a) {
    const r = apply(f, me, a);
    for (const e of a) {
      if (!(e instanceof HTMLIFrameElement)) continue;
      try {
        if (!target) { Object.defineProperty(e, 'contentWindow', { value: self }); continue }
        const [from, name] = owner(target), to = target.split('.').slice(0, -1).reduce((o, k) => o?.[k], e.contentWindow);
        if (to && from) to[name] = from[name];
      } catch {}
    }
    return r;
  } });
}

/// remove-attr ra
function removeAttribute(names = '', selector = '', when = '') {
  const { ready, watch } = lys(), list = names.split(/\s*\|\s*/).filter(Boolean), where = selector || list.map(n => `[${CSS.escape(n)}]`).join(',');
  const run = () => { for (const e of document.querySelectorAll(where)) for (const n of list) e.removeAttribute(n) };
  ready(() => { run(); if (/stay/.test(when)) watch(run, { attributes: true, attributeFilter: list }) }, when);
}

/// remove-class rc
function removeClass(names = '', selector = '', when = '') {
  const { ready, watch } = lys(), list = names.split(/\s*\|\s*/).filter(Boolean), where = selector || list.map(n => '.' + CSS.escape(n)).join(',');
  const run = () => { for (const e of document.querySelectorAll(where)) e.classList.remove(...list) };
  ready(() => { run(); if (/stay/.test(when)) watch(run, { attributes: true, attributeFilter: ['class'] }) }, when);
}

/// set-attr
function setAttribute(selector = '', name = '', value = '') {
  const { ready, watch } = lys(), other = /^\[([^\]]+)\]$/.exec(value);
  if (!other && !/^(|true|false|\d{1,5})$/.test(value) || /^on/i.test(name)) return;
  const run = () => { for (const e of document.querySelectorAll(selector)) {
    const v = other ? e.getAttribute(other[1]) ?? '' : value;
    if (e.getAttribute(name) !== v) e.setAttribute(name, v);
  } };
  ready(() => { run(); watch(run) });
}

/// trusted-set-attr trusted
function trustedSetAttribute(selector = '', name = '', value = '') {
  const { ready, watch } = lys();
  const run = () => { for (const e of document.querySelectorAll(selector)) if (e.getAttribute(name) !== value) e.setAttribute(name, value) };
  ready(() => { run(); watch(run) });
}

/// text.fn
/* Calls `act` with each element of this kind that the page adds. */
function lysNodes(tag, act) {
  const { pattern } = lys(), name = tag.startsWith('/') ? pattern(tag) : n => n.toLowerCase() === tag.toLowerCase();
  const see = n => {
    if (name(n.nodeName) && n !== document.currentScript && n.textContent) act(n);
    if (n.nodeType === 1) for (const c of n.childNodes) see(c);
  };
  const added = n => see(n.nodeType === 3 && n.parentNode && tag !== '#text' ? n.parentNode : n);
  new MutationObserver(all => { for (const m of all) m.addedNodes.forEach(added) }).observe(document, { childList: true, subtree: true });
  if (document.documentElement) see(document.documentElement);
}

/// remove-node-text rmnt
function removeText(tag = '', needle = '', ...more) {
  const { pattern, options } = lys(), test = pattern(needle), o = options(more), also = pattern(o.condition || '');
  lysNodes(tag, n => { if (test(n.textContent) && also(n.textContent)) n.textContent = '' });
}

/// trusted-replace-node-text trusted-rpnt replace-node-text rpnt trusted
function replaceText(tag = '', from = '', to = '', ...more) {
  const { pattern, options, replaced } = lys(), change = replaced(from, to), also = pattern(options(more).condition || ''), done = new WeakSet;
  const policy = self.trustedTypes?.createPolicy('lys' + Math.random().toString(36).slice(2), { createScript: s => s });
  lysNodes(tag, n => {
    if (done.has(n) || !also(n.textContent)) return;
    const text = change(n.textContent);
    if (text === n.textContent) return;
    done.add(n);
    n.textContent = policy && n instanceof HTMLScriptElement ? policy.createScript(text) : text;
  });
}

/// cookie.fn
function lysCookie(name, value, path, reload, age, domain) {
  const shown = document.cookie.split(/;\s*/).find(c => c.startsWith(name + '='));
  if (shown === name + '=' + value) return;
  let text = `${name}=${value}; path=${path || '/'}`;
  if (age) text += `; expires=${new Date(Date.now() + age * 1000).toUTCString()}`;
  if (domain) text += `; domain=${domain}`;
  document.cookie = text;
  if (reload && document.cookie.includes(name + '=' + value)) location.reload();
}

/// set-cookie
function setCookie(name = '', value = '', path = '') {
  // The answers to a cookie question, and nothing that could sign someone in.
  const simple = /^(true|false|yes|y|no|n|ok|on|off|accept|accepted|reject|rejected|allow|allowed|deny|denied|disallow|disallowed|enable|enabled|disable|disabled|necessary|required|essential|functional|hide|hidden|close|closed|checked|unchecked|dismiss|dismissed|approved|disapproved|forever|never|none|opt-?in|opt-?out|default|unset|all|\d{1,5}|)$/i;
  if (simple.test(value)) lysCookie(name, value, path);
}

/// set-cookie-reload
function setCookieReload(name = '', value = '', path = '') {
  if (/^[\w-]{0,20}$/.test(value)) lysCookie(name, value, path, true);
}

/// trusted-set-cookie trusted
function trustedSetCookie(name = '', value = '', age = '', path = '', ...more) {
  const { options } = lys(), o = options(more);
  const v = value === '$currentDate$' ? new Date().toUTCString() : value.replaceAll('$now$', Date.now());
  lysCookie(name, v, path, o.reload, age === '1year' ? 31536000 : age === '1day' ? 86400 : +age || 0, o.domain);
}

/// remove-cookie cookie-remover
function removeCookie(needle = '', ...more) {
  const { pattern, options } = lys(), test = pattern(needle), when = options(more).when;
  const run = () => {
    const parts = location.hostname.split('.'), domains = ['', ...parts.map((_, i) => '; domain=.' + parts.slice(i).join('.'))];
    for (const c of document.cookie.split(/;\s*/)) {
      const name = c.split('=')[0];
      if (!name || needle && !test(name)) continue;
      for (const d of domains) for (const p of ['', '; path=/']) document.cookie = `${name}=; expires=Thu, 01 Jan 1970 00:00:00 GMT${p}${d}`;
    }
  };
  run(); addEventListener('beforeunload', run);
  if (when) for (const e of when.split(/\s+/)) document.addEventListener(e, run, { passive: true });
}

/// storage.fn
function lysStorage(store, name, value) {
  try {
    if (value === '$remove$') {
      const re = /^\/(.+)\/([a-z]*)$/.exec(name);
      for (const k of Object.keys(store)) if (re ? new RegExp(re[1], re[2]).test(k) : k === name) store.removeItem(k);
    } else if (store.getItem(name) !== value) store.setItem(name, value);
  } catch {}
}
function lysStored(value) {
  const v = { emptyArr: '[]', emptyObj: '{}', "''": '' }[value] ?? value;
  return /^(\{\}|\[\]|"?[\w-]{0,20}"?|\$remove\$)$/.test(v) ? v : null;
}
function lysDated(value) {
  return value.replaceAll('$now$', Date.now()).replaceAll('$currentISODate$', new Date().toISOString()).replaceAll('$currentDate$', Date());
}

/// set-local-storage-item
function setLocal(name = '', value = '') { const v = lysStored(value); if (v !== null) lysStorage(localStorage, name, v) }

/// set-session-storage-item
function setSession(name = '', value = '') { const v = lysStored(value); if (v !== null) lysStorage(sessionStorage, name, v) }

/// trusted-set-local-storage-item trusted
function trustedSetLocal(name = '', value = '') { lysStorage(localStorage, name, lysDated(value)) }

/// trusted-set-session-storage-item trusted
function trustedSetSession(name = '', value = '') { lysStorage(sessionStorage, name, lysDated(value)) }

/// trusted-click-element trusted
function clickElement(selectors = '', condition = '', delay = '') {
  const { watch, pattern } = lys(), steps = selectors.split(/\s*,\s*(?![^(]*\))/).filter(Boolean);
  const m = /^(!?)(cookie|localStorage):(.*)$/.exec(condition);
  if (m) {
    const all = m[2] === 'cookie' ? document.cookie.split(/;\s*/) : Object.keys(localStorage);
    if (all.some(pattern(m[3])) === !!m[1]) return;
  }
  let observer = null, busy = false;
  const run = async () => {
    const e = !busy && steps.length && document.querySelector(steps[0]);
    if (!e) return;
    busy = true; steps.shift();
    await new Promise(d => setTimeout(d, +delay || 50));
    e.click();
    busy = false;
    if (steps.length) run(); else observer?.disconnect();
  };
  observer = watch(run, { attributes: true });
  run(); setTimeout(() => observer.disconnect(), 15000);
}

/// window.open-defuser nowoif prevent-window-open no-window-open-if
function preventOpen(needle = '', delay = '') {
  const { replace, apply, pattern } = lys(), test = pattern(needle === '0' || needle === '1' ? '' : needle);
  replace('open', { apply(f, me, a) {
    if (!test(a.join(' '))) return apply(f, me, a);
    if (!delay) return null;
    const frame = document.createElement('iframe');
    frame.style.cssText = 'position:fixed;top:-1px;left:-1px;width:1px;height:1px;border:0';
    document.documentElement.append(frame);
    setTimeout(() => frame.remove(), (+delay || 1) * 1000);
    return frame.contentWindow;
  } });
}

/// noeval
function noEval() { lys().replace('eval', { apply() {} }) }

/// noeval-if prevent-eval-if
function noEvalIf(needle = '') {
  const { replace, apply, pattern } = lys(), test = pattern(needle);
  replace('eval', { apply: (f, me, a) => test(a[0]) ? undefined : apply(f, me, a) });
}

/// nowebrtc
function noCalls() {
  const nothing = () => Promise.resolve();
  if (self.RTCPeerConnection) self.RTCPeerConnection = class {
    close() {} addEventListener() {} removeEventListener() {} createDataChannel() { return { close() {}, send() {} } }
    createOffer() { return Promise.resolve({}) } setRemoteDescription() { return nothing() } setLocalDescription() { return nothing() }
  };
}

/// href-sanitizer
function cleanLinks(selector = '', source = 'text') {
  const { ready, watch } = lys();
  const read = e => {
    if (source === 'text') return e.textContent.trim();
    if (/^\[.+\]$/.test(source)) return e.getAttribute(source.slice(1, -1)) || '';
    const [name, ...then] = source.slice(1).split(/\s+/), v = new URL(e.href, location.href).searchParams.get(name) || '';
    return then.includes('-base64') ? atob(v) : v;
  };
  const run = () => { for (const e of document.querySelectorAll(selector)) {
    try { const u = new URL(read(e)); if (e.href && /^https?:$/.test(u.protocol) && u.href !== e.href) e.href = u.href } catch {}
  } };
  ready(() => { run(); watch(run) });
}

/// disable-newtab-links
function sameTabLinks() {
  document.addEventListener('click', e => { if (e.target.closest?.('a[target="_blank"]')) e.preventDefault() }, true);
}

/// refresh-defuser prevent-refresh
function preventRefresh(delay = '') {
  lys().ready(() => {
    const m = document.querySelector('meta[http-equiv="refresh" i][content]');
    if (m) setTimeout(() => self.stop(), (+delay || parseInt(m.content) || 0) * 1000);
  });
}

/// prevent-dialog
function preventDialog(needle = '') {
  const test = lys().pattern(needle);
  for (const k of ['alert', 'confirm', 'prompt']) { const f = self[k]; self[k] = text => test(text ?? '') ? undefined : f(text) }
}

/// spoof-css
function spoofStyle(selector = '', ...more) {
  const { replace, apply, options } = lys(), camel = k => k.replace(/-(.)/g, (_, c) => c.toUpperCase());
  const own = new Map(Object.entries(options(more)).map(([k, v]) => [camel(k), v]));
  replace('getComputedStyle', { apply(f, me, a) {
    const s = apply(f, me, a);
    if (!(a[0] instanceof Element) || !a[0].matches(selector)) return s;
    return new Proxy(s, { get(o, k) {
      if (k === 'getPropertyValue') return n => own.get(camel(n)) ?? o.getPropertyValue(n);
      const v = own.get(camel(String(k))) ?? o[k];
      return typeof v === 'function' ? v.bind(o) : v;
    } });
  } });
}

/// close-window window-close-if
function closeWindow(needle = '') {
  if (!needle || lys().pattern(needle)(location.pathname + location.search)) self.close();
}

/// nobab bab-defuser
function noBlockAdBlock() {
  const { replace, apply } = lys(), signs = ['blockadblock', 'babasbm', "getItem('babn')"];
  replace('eval', { apply(f, me, a) {
    if (!signs.some(s => String(a[0]).includes(s))) return apply(f, me, a);
    document.body?.style.removeProperty('visibility');
    document.getElementById('babasbmsgx')?.remove();
  } });
}

/// nofab fuckadblock.js-3.2.0
function noAdBlockCheck() {
  class Quiet { check() {} clearEvent() {} emitEvent() {} setOption() {} on(found, f) { if (!found) f(); return this } onDetected() { return this } onNotDetected(f) { f(); return this } }
  const one = new Quiet;
  for (const k of ['FuckAdBlock', 'BlockAdBlock', 'SniffAdBlock']) Object.defineProperty(self, k, { get: () => Quiet, set() {} });
  for (const k of ['fuckAdBlock', 'blockAdBlock', 'sniffAdBlock']) Object.defineProperty(self, k, { get: () => one, set() {} });
}

/// popads-dummy
function noPopAds() {
  for (const k of ['PopAds', 'popns']) { delete self[k]; Object.defineProperty(self, k, { value: {} }) }
}

/// popads popads.net
function stopPopAds() {
  const fail = lys().stop();
  for (const k of ['PopAds', 'popns']) { delete self[k]; Object.defineProperty(self, k, { set: fail }) }
}

/// edit.fn
/* Small changes to an object, written as a path and what to do there, such as `..ads.*[?.kind=="video"].show=false`.
   A path alone removes what it finds. */
function lysEdit(text) {
  const { plain } = lys(), compare = {
    '==': (a, b) => a === b, '!=': (a, b) => a !== b,
    '^=': (a, b) => String(a).startsWith(b), '$=': (a, b) => String(a).endsWith(b), '*=': (a, b) => String(a).includes(b),
    '=': (a, b) => b.test(String(a)),
  };
  let rest = text.replace(/^v2:/, '');
  const take = re => { const m = re.exec(rest); if (m) rest = rest.slice(m[0].length); return m };
  const expression = /^\/((?:[^\/\\]|\\.)+)\/([a-z]*)/;
  const value = () => {
    const m = take(expression);
    if (m) return new RegExp(m[1], m[2]);
    const v = take(/^"(?:[^"\\]|\\.)*"|^[^\]]+/);
    return JSON.parse(v[0]);
  };
  const path = () => {
    const steps = [];
    take(/^[$@]/);
    for (let first = true; ; first = false) {
      const deep = !!take(/^\.\./), dot = deep || !!take(/^\./);
      if (take(/^\[\?/)) {
        const not = !!take(/^!/), inner = path(), sign = take(/^(?:[=!^$*]=|=)/)?.[0], wanted = sign && value();
        take(/^\]/);
        const fits = v => find([[{ v }, 'v']], inner).some(([o, k]) => !sign || compare[sign](o[k], wanted));
        steps.push({ deep, test: v => fits(v) !== not });
        continue;
      }
      if (!dot && !first) return steps;
      let m;
      if (take(/^\*/)) steps.push({ deep, name: () => true });
      else if (m = take(expression)) steps.push({ deep, name: (r => k => r.test(k))(new RegExp(m[1], m[2])) });
      else if (m = take(/^[\w$-]+/)) steps.push({ deep, name: (n => k => k === n)(m[0]), one: m[0] });
      else return steps;
    }
  };
  const inside = v => v !== null && typeof v === 'object';
  const all = places => {
    const v = [], seen = new Set, add = ([o, k]) => {
      v.push([o, k]);
      if (inside(o[k]) && !seen.has(o[k])) { seen.add(o[k]); for (const x of Object.keys(o[k])) add([o[k], x]) }
    };
    places.forEach(add);
    return v;
  };
  const find = (places, steps) => {
    for (const s of steps) {
      if (!places.length) return places;
      if (s.deep) places = all(places);
      places = s.test ? places.filter(([o, k]) => s.test(o[k])) : places.flatMap(([o, k]) => {
        const v = o[k];
        if (!inside(v)) return [];
        return s.one ? Object.hasOwn(v, s.one) ? [[v, s.one]] : [] : Object.keys(v).filter(s.name).map(x => [v, x]);
      });
    }
    return places;
  };
  const steps = path(), sign = take(/^\+?=/)?.[0], swap = sign === '=' && take(/^repl\((.*)\)$/s);
  const made = swap ? JSON.parse(swap[1]) : sign && JSON.parse(rest), from = swap && (made.regex ? plain(made.regex[0] === '/' ? made.regex : `/${made.regex}/`) : made.pattern);
  const act = ([o, k]) => {
    if (swap) { if (typeof o[k] === 'string') o[k] = o[k].replace(from, made.replacement) }
    else if (sign === '+=') { if (inside(o[k])) Object.assign(o[k], structuredClone(made)) }
    else if (sign) o[k] = structuredClone(made);
    else if (Array.isArray(o)) o.splice(k, 1);
    else delete o[k];
  };
  const edit = v => { const root = { v }, found = find([[root, 'v']], steps); found.reverse().forEach(act); return [root.v, found.length > 0] };
  const finds = v => find([[{ v }, 'v']], steps).length > 0;
  return { finds, edit, removes: !sign, text: t => { try { const [v, done] = edit(JSON.parse(t)); return done ? JSON.stringify(v) : t } catch { return t } } };
}
function lysEditParse(rule, more) {
  const { replace, apply, pattern, options } = lys(), test = pattern((options(more).matches || '').replace(/^'(.*)'$/s, '$1'));
  replace('JSON.parse', { apply(f, me, a) {
    const o = apply(f, me, a);
    try { return test(a[0]) ? rule.edit(o)[0] : o } catch { return o }
  } });
  replace('Response.prototype.json', { apply: (f, me, a) => apply(f, me, a).then(o => { try { return rule.edit(o)[0] } catch { return o } }) });
}
function lysEditSent(rule, conditions) {
  const { replace, apply, wanted, request } = lys(), test = wanted(conditions);
  replace('fetch', { apply(f, me, a) {
    try {
      if (!test(request(a))) return apply(f, me, a);
      if (typeof a[1]?.body === 'string') return apply(f, me, [a[0], { ...a[1], body: rule.text(a[1].body) }]);
      if (a[0] instanceof Request && a[0].body && !a[1]) {
        return a[0].clone().text().then(old => { const now = rule.text(old); return apply(f, me, now === old ? a : [new Request(a[0], { body: now })]) });
      }
    } catch {}
    return apply(f, me, a);
  } });
}

/// json-edit
function jsonEdit(path = '', ...more) {
  const rule = lysEdit(path);
  if (rule.removes) lysEditParse(rule, more);
}

/// trusted-json-edit trusted
function trustedJsonEdit(path = '', ...more) { lysEditParse(lysEdit(path), more) }

/// json-edit-fetch-response
function jsonEditFetch(path = '', ...more) {
  const { answers, options } = lys(), rule = lysEdit(path);
  if (rule.removes) answers(options(more).propsToMatch, rule.text);
}

/// trusted-json-edit-fetch-response trusted
function trustedJsonEditFetch(path = '', ...more) {
  const { answers, options } = lys(), list = more[0] === '' ? more.slice(1) : more;
  answers(options(list).propsToMatch, lysEdit(path).text);
}

/// json-edit-xhr-response
function jsonEditCall(path = '', ...more) {
  const { calls, options } = lys(), rule = lysEdit(path);
  if (rule.removes) calls(options(more).propsToMatch, rule.text);
}

/// trusted-json-edit-xhr-response trusted
function trustedJsonEditCall(path = '', ...more) {
  const { calls, options } = lys();
  calls(options(more).propsToMatch, lysEdit(path).text);
}

/// json-edit-fetch-request
function jsonEditSent(path = '', ...more) {
  const { options } = lys(), rule = lysEdit(path);
  if (rule.removes) lysEditSent(rule, more.length === 1 ? more[0] : options(more).propsToMatch);
}

/// trusted-json-edit-fetch-request trusted
function trustedJsonEditSent(path = '', ...more) {
  const { options } = lys();
  lysEditSent(lysEdit(path), more.length === 1 ? more[0] : options(more).propsToMatch);
}

/// trusted-edit-inbound-object trusted
function editArgument(chain = '', place = '', path = '') {
  const { replace, apply } = lys(), rule = lysEdit(path);
  replace(chain, { apply(f, me, a) {
    try {
      const old = a[+place];
      // The page keeps its own object as it was.
      if (old && typeof old === 'object' && rule.finds(old)) { a = [...a]; a[+place] = rule.edit(structuredClone(old))[0] }
    } catch {}
    return apply(f, me, a);
  } });
}
