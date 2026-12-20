// Decrypts a shared space, folder or split view with the key of the link, and lists its pages.
// What is shared, what opens it, and what to say when there is nothing to show.
const texts = {
  ar: ["الفتح في Lys", "انتهت صلاحية هذا الرابط أو لم يعد موجودًا.", "هذا الرابط غير مكتمل."],
  de: ["In Lys öffnen", "Dieser Link ist abgelaufen oder existiert nicht mehr.", "Dieser Link ist unvollständig."],
  en: ["Open in Lys", "This link has expired or no longer exists.", "This link is incomplete."],
  es: ["Abrir en Lys", "Este enlace ha caducado o ya no existe.", "Este enlace está incompleto."],
  fr: ["Ouvrir dans Lys", "Ce lien a expiré ou n’existe plus.", "Ce lien est incomplet."],
  it: ["Apri in Lys", "Questo link è scaduto o non esiste più.", "Questo link è incompleto."],
  ja: ["Lys で開く", "このリンクは期限切れか、すでに存在しません。", "このリンクは不完全です。"],
  ko: ["Lys에서 열기", "이 링크는 만료되었거나 더 이상 존재하지 않습니다.", "이 링크는 완전하지 않습니다."],
  pl: ["Otwórz w Lys", "Ten link wygasł lub już nie istnieje.", "Ten link jest niekompletny."],
  pt: ["Abrir no Lys", "Este link expirou ou já não existe.", "Este link está incompleto."],
  ru: ["Открыть в Lys", "Срок действия ссылки истёк, или её больше нет.", "Ссылка неполная."],
  tr: ["Lys’te aç", "Bu bağlantının süresi doldu veya artık yok.", "Bu bağlantı eksik."],
  zh: ["在 Lys 中打开", "此链接已过期或不再存在。", "此链接不完整。"],
};
const language = navigator.languages.map(l => l.slice(0, 2)).find(l => texts[l]) || "en";
const [openText, goneText, brokenText] = texts[language];
document.documentElement.lang = language;
document.documentElement.dir = language === "ar" ? "rtl" : "ltr";

const $ = id => document.getElementById(id);
const bytes = text => Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0));
const make = (tag, text) => Object.assign(document.createElement(tag), { textContent: text });
function say(text) {
  $("message").textContent = text;
  $("message").hidden = false;
}
function list(tabs) {
  const ul = document.createElement("ul");
  for (const tab of tabs) {
    // The content comes from a stranger: nothing but ordinary addresses.
    if (!/^https?:\/\//i.test(tab.url)) continue;
    const a = document.createElement("a");
    a.href = tab.url;
    a.rel = "noopener noreferrer";
    a.target = "_blank";
    a.append(make("b", tab.name || tab.title || tab.url), make("span", new URL(tab.url).host));
    const li = document.createElement("li");
    li.append(a);
    ul.append(li);
  }
  return ul;
}

async function show() {
  const id = location.pathname.split("/")[2];
  const secret = location.hash.slice(1);
  if (!/^[\w-]{43}$/.test(secret)) return say(brokenText);
  const answer = await fetch("/v1/shares/" + encodeURIComponent(id));
  if (!answer.ok) return say(goneText);
  const data = bytes((await answer.json()).data);
  const key = await crypto.subtle.importKey("raw", bytes(secret), "AES-GCM", false, ["decrypt"]);
  let share;
  try {
    const rules = { name: "AES-GCM", iv: data.slice(0, 12), additionalData: new TextEncoder().encode("share") };
    share = JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt(rules, key, data.slice(12))));
  } catch {
    return say(brokenText);
  }
  document.title = $("name").textContent = share.name || "Lys";
  Object.assign($("add"), { textContent: openText, href: `/s/${id}/add#${secret}`, hidden: false });

  const folders = share.folders || [];
  const tabs = (share.tabs || []).map(t => ({ ...t, folder: t.folder || 0 }));
  const parts = [[null, 0], ...folders.map(f => [f.name, f.id])];
  for (const [name, folder] of parts) {
    const inside = tabs.filter(t => t.folder === folder);
    if (!inside.length) continue;
    if (name) $("content").append(make("h2", name));
    $("content").append(list(inside));
  }
}
show().catch(() => say(goneText));
