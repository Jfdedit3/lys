"""Uses Lys on a phone or an emulator, as a finger would: python3 phone.py <app.apk> <folder for the pictures>

`adb` has to see one device. Lys and what it holds are taken out of it first.
"""

import http.server
import pathlib
import re
import subprocess
import sys
import threading
import time
import xml.etree.ElementTree as ET

HERE = pathlib.Path(__file__).parent
PORT = 8099
SITE = f"http://localhost:{PORT}"
apk, pictures = sys.argv[1], pathlib.Path(sys.argv[2])
app = sys.argv[3] if len(sys.argv) > 3 else "fr.lys.browser"
pictures.mkdir(parents=True, exist_ok=True)
failed = []

# In the list of the tabs, a line says all that it holds.
TEST_TAB = re.compile("^Page de test Fermer")
FOLDER = re.compile("^Projet")


class Server(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a):
        super().__init__(*a, directory=str(HERE / "site"))

    def do_GET(self):
        if self.path == "/file.zip":
            self.send_response(200)
            self.send_header("Content-Type", "application/zip")
            self.send_header("Content-Length", "300000")
            self.end_headers()
            self.wfile.write(b"PK" + b"\0" * 299998)
        else:
            super().do_GET()

    def log_message(self, *a):
        pass


def adb(*a, binary=False):
    r = subprocess.run(["adb", *a], capture_output=True, timeout=120)
    return r.stdout if binary else r.stdout.decode(errors="replace")


def shell(line):
    return adb("shell", line)


def nodes():
    for _ in range(5):
        text = adb("exec-out", "uiautomator dump --compressed /dev/tty 2>/dev/null")
        start, end = text.find("<?xml"), text.rfind("</hierarchy>")
        if start >= 0 and end > 0:
            return list(ET.fromstring(text[start : end + 12]).iter("node"))
        time.sleep(0.5)
    return []


def find(what):
    """Something on the screen whose text or description is this, or fits it when it is a pattern."""
    fits = what.search if isinstance(what, re.Pattern) else lambda t: t.strip() == what
    for n in nodes():
        if fits(n.get("text", "")) or fits(n.get("content-desc", "")):
            return n
    return None


def wait(what, seconds=20):
    end = time.time() + seconds
    while time.time() < end:
        n = find(what)
        if n is not None:
            return n
        time.sleep(0.4)
    raise AssertionError(f"not on the screen: {what}")


def middle(n):
    x, y, right, bottom = map(int, re.findall(r"\d+", n.get("bounds")))
    return (x + right) // 2, (y + bottom) // 2


def tap(what, seconds=20):
    x, y = middle(wait(what, seconds))
    shell(f"input tap {x} {y}")
    time.sleep(0.8)


def hold(what):
    x, y = middle(wait(what))
    shell(f"input swipe {x} {y} {x} {y} 900")
    time.sleep(0.8)


def field(n=0, seconds=15):
    """Fields only say what is in them."""
    end = time.time() + seconds
    while time.time() < end:
        v = [x for x in nodes() if x.get("class") == "android.widget.EditText"]
        if len(v) > n:
            x, y = middle(v[n])
            shell(f"input tap {x} {y}")
            time.sleep(0.8)
            return
        time.sleep(0.4)
    raise AssertionError(f"no field {n}")


def page_bottom():
    """Where the page ends, for what Android does not describe."""
    return int(re.findall(r"\d+", wait("Onglets").get("bounds"))[1])


def gone(what):
    time.sleep(0.5)
    assert find(what) is None, f"still on the screen: {what}"


def back():
    shell("input keyevent KEYCODE_BACK")
    time.sleep(0.8)


def picture(name):
    (pictures / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", binary=True))


def go(address):
    tap(re.compile("^(Chercher ou saisir une adresse|localhost.*|Réglages|Historique)$"))
    shell("input keyevent KEYCODE_MOVE_END")
    shell(f"input text '{address}'")
    shell("input keyevent KEYCODE_ENTER")
    time.sleep(1)


def start(address=""):
    link = f"-a android.intent.action.VIEW -d {address}" if address else ""
    shell(f"am start -W -n {app}/fr.lys.browser.MainActivity {link}")


def step(f):
    """Goes on after a failure, from the first screen, to see all that is wrong at once."""
    print(f"- {f.__name__.replace('_', ' ')}", flush=True)
    try:
        f()
    except Exception as e:
        failed.append(f.__name__)
        print(f"  FAILED: {e}", flush=True)
        print("  seen:", [n.get("text") or n.get("content-desc") for n in nodes() if n.get("text") or n.get("content-desc")])
        picture(f"failed_{f.__name__}")
        for _ in range(3):
            if find("Menu") is not None and find("Nouvel espace") is None:
                break
            back()


def opens_a_link():
    start(f"{SITE}/")
    wait("Bonjour Lys", 60)
    wait("pont undefined undefined")
    wait("gpc true")
    picture("01_site")


def blocks_ads():
    # The lists come from the network the first time.
    for _ in range(20):
        n = find(re.compile(r"Bloqués sur cette page : \d+"))
        if n is not None and not n.get("content-desc").endswith(" 0"):
            return picture("02_blocked")
        tap("Recharger")
        time.sleep(4)
    raise AssertionError("nothing is blocked")


def keeps_a_favorite():
    tap("Menu")
    picture("03_menu")
    tap("Ajouter aux favoris")
    tap("Menu")
    wait("Retirer des favoris")
    back()


def refuses_traps():
    tap("piège")
    wait("Bonjour Lys")
    gone("Apparence")
    tap("piège 2")
    time.sleep(1)
    gone("Apparence")
    picture("04_trap")
    if find("Bonjour Lys") is None:
        back()
    wait("Bonjour Lys")


def asks_for_the_position():
    tap("position")
    wait(re.compile("Demande l'accès : Position"))
    picture("05_ask")
    tap("Bloquer")
    wait("position refusée 1")


def follows_links():
    tap("lien simple")
    wait("Deuxième page")
    back()
    wait("Bonjour Lys")
    tap("nouvelle fenêtre")
    wait("Deuxième page")
    wait("2")
    back()
    wait("Bonjour Lys")


def shows_the_menu_of_a_link():
    hold("lien simple")
    wait("Copier le lien")
    picture("06_link")
    back()


def finds_words():
    tap("lien simple")
    wait("Deuxième page")
    tap("Menu")
    tap("Chercher dans la page")
    shell("input text mots")
    wait("Résultat 1 sur 2")
    picture("07_find")
    back()
    back()
    if find("Deuxième page") is not None:
        back()
    wait("Bonjour Lys")


def downloads():
    tap("fichier")
    time.sleep(3)
    tap("blob")
    picture("08_blob")
    time.sleep(3)
    tap("Menu")
    tap("Téléchargements")
    wait(re.compile(r"^file.*\.zip"))
    wait(re.compile("^fait"))
    picture("08_downloads")
    back()
    wait("Bonjour Lys")


def opens_a_new_tab():
    tap("Nouvel onglet")
    wait("Nouvel onglet")
    time.sleep(1)
    picture("09_home")
    go("localhost:8099/b.html")
    wait("Deuxième page")


def lists_the_tabs():
    tap("Onglets")
    wait(TEST_TAB)
    picture("10_tabs")
    hold(TEST_TAB)
    wait("Renommer")
    picture("11_tab_menu")
    tap("Nouveau dossier")
    time.sleep(1)
    picture("12_folder")
    shell("input text Projet")
    shell("input keyevent KEYCODE_ENTER")
    wait(FOLDER)
    tap("Nouvel espace")
    time.sleep(1)
    shell("input text Travail")
    shell("input keyevent KEYCODE_ENTER")
    wait(re.compile("^Travail"))
    picture("13_space")
    tap("Perso")
    wait(FOLDER)
    tap(TEST_TAB)
    wait("Bonjour Lys")


def shows_the_settings():
    tap("Menu")
    tap("Réglages")
    wait("Général")
    picture("14_settings")
    tap("Apparence")
    tap("Clair")
    time.sleep(1)
    picture("15_light")
    tap("Sombre")
    tap("Confidentialité")
    time.sleep(1)
    picture("16_privacy")
    back()
    wait("Bonjour Lys")


def shows_the_history():
    tap("Menu")
    tap("Historique")
    wait(re.compile("enregistré uniquement sur ce téléphone"))
    picture("17_history")
    back()


def forgets_private_tabs():
    tap("Menu")
    tap("Nouvel onglet privé")
    go("localhost:8099/b.html?secret")
    wait("Deuxième page")
    picture("18_private")
    tap("Onglets")
    picture("19_private_tabs")
    back()
    tap("Menu")
    tap("Historique")
    time.sleep(1.5)
    gone(re.compile("secret"))
    back()


def explains_errors():
    tap("Nouvel onglet")
    go("nothing.lys.test")
    wait("Cette adresse n'existe pas", 40)
    tap("Menu")
    tap("Historique")
    time.sleep(1.5)
    gone(re.compile("^(nothing.lys.test|.*non disponible)"))
    back()
    wait("Cette adresse n'existe pas")
    picture("20_error")


def comes_back():
    shell("input keyevent KEYCODE_HOME")
    time.sleep(2)
    shell("input swipe 540 1900 540 500 300")
    time.sleep(2)
    picture("23_icon")
    shell(f"am force-stop {app}")
    start()
    time.sleep(3)
    tap("Onglets", 40)
    wait(FOLDER)
    wait(TEST_TAB)
    gone(re.compile("secret"))
    picture("21_back")
    tap(TEST_TAB)
    wait("Bonjour Lys")


def tool(name):
    tap("Menu")
    tap("Outils de la page")
    tap(name)


def visit(page, sign):
    tap("Nouvel onglet")
    go(f"localhost:8099/{page}")
    wait(sign)


def plays_videos():
    visit("video.html", "Un film")
    tap("jouer")
    wait("Mettre le lecteur Lys à la place de celui du site ?")
    picture("30_player_ask")
    tap("Toujours sur ce site")
    wait(re.compile("lecteur Lys"))
    time.sleep(1)
    picture("31_player_inline")
    # The button of the player that fills the screen, while it shows.
    y = middle(wait("Un film"))[1] + 300
    shell(f"input tap 300 {y}")
    x, full = middle(wait("Plein écran"))
    time.sleep(3)
    shell(f"input tap 300 {y}; sleep 0.6; input tap {x} {full}")
    time.sleep(3)
    assert find("Menu") is None, "the player does not fill the screen"
    picture("32_player_full")
    # The film goes on in a small window.
    shell("input keyevent KEYCODE_HOME")
    time.sleep(3)
    picture("33_player_float")
    pinned = shell("dumpsys activity activities | grep -c 'mode=pinned'").strip()
    assert pinned != "0", "the film does not float"
    start()
    time.sleep(2)
    back()
    wait("Un film")


def keeps_passwords():
    visit("login.html", "Connexion")
    field(0)
    shell("input text marie")
    field(1)
    shell("input text motdepasse")
    shell("input keyevent KEYCODE_ENTER")
    wait("bienvenue marie")
    wait(re.compile(r"Enregistrer le mot de passe \(marie\)"))
    picture("34_password")
    tap("Enregistrer")
    tap("Recharger")
    time.sleep(1)
    field(0)
    tap("Autoriser")
    wait("rempli : marie 10")
    picture("35_filled")
    back()


def reads_articles():
    visit("article.html", "The old lighthouse")
    tool("Mode lecture")
    time.sleep(1.5)
    picture("36_reader")
    tool("Mode lecture")


def hides_elements():
    tool("Cacher un élément de la page")
    tap("Encart gênant")
    picture("37_pick")
    # The three buttons are in the middle, above the bottom of the page.
    shell(f"input tap 350 {page_bottom() - 125}")
    gone("Encart gênant")
    tap("Recharger")
    time.sleep(2)
    gone("Encart gênant")


def translates_pages():
    tool("Traduire la page")
    wait(re.compile("Langue à télécharger une fois"), 60)
    picture("38_language")
    tap("Télécharger et traduire")
    wait(re.compile("phare", re.IGNORECASE), 240)
    picture("39_translated")


def shows_the_tools():
    tap("Menu")
    tap("Outils de la page")
    picture("40_tools")
    tap("QR code de l'adresse")
    time.sleep(1)
    picture("41_code")
    back()
    tool("Capturer la partie visible")
    time.sleep(2)
    tap("Menu")
    tap("Agrandir")
    time.sleep(1)
    picture("42_larger")
    tap("Menu")
    tap("Réduire")


def shows_more_settings():
    tap("Menu")
    tap("Réglages")
    wait("Général")
    for i, name in enumerate(["Mots de passe", "Autorisations des sites", "Pages web", "Espaces"]):
        field(0)
        shell("input keyevent KEYCODE_MOVE_END")
        for _ in range(12):
            shell("input keyevent KEYCODE_DEL")
        shell("input text " + ["marie", "Position", "lecteur", "Verrouiller"][i])
        time.sleep(1.5)
        back()
        picture(f"5{i}_settings")
    back()


def locks_a_space():
    shell("locksettings set-pin 1234")
    shell(f"am force-stop {app}")
    start()
    time.sleep(3)
    tap("Menu", 40)
    tap("Réglages")
    wait("Général")
    field(0)
    shell("input text Verrouiller")
    time.sleep(1.5)
    back()
    picture("60_lock_setting")
    tap("Verrouiller cet espace")
    time.sleep(3)
    picture("61_lock_asks")
    shell("input text 1234; input keyevent KEYCODE_ENTER")
    time.sleep(2)
    shell("input keyevent KEYCODE_HOME")
    time.sleep(2)
    start()
    wait("Perso est verrouillé")
    picture("62_locked")
    tap("Onglets")
    gone(TEST_TAB)
    back()
    tap("Déverrouiller")
    time.sleep(3)
    shell("input text 1234; input keyevent KEYCODE_ENTER")
    time.sleep(2)
    gone("Perso est verrouillé")
    # The settings have a section with the same name.
    x, y = max((middle(n) for n in nodes() if n.get("content-desc") == "Onglets"), key=lambda p: p[1])
    shell(f"input tap {x} {y}")
    time.sleep(1)
    wait(TEST_TAB)
    picture("63_open")
    back()
    shell("locksettings clear --old 1234")


def turns():
    shell("settings put system accelerometer_rotation 0")
    shell("settings put system user_rotation 1")
    time.sleep(2)
    wait("Bonjour Lys")
    picture("22_turned")
    shell("settings put system user_rotation 0")


threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Server).serve_forever, daemon=True).start()
adb("reverse", f"tcp:{PORT}", f"tcp:{PORT}")
adb("uninstall", app)
answer = adb("install", apk)
assert "Success" in answer, answer
shell(f"cmd locale set-app-locales {app} --locales fr-FR")
for scale in ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"]:
    shell(f"settings put global {scale} 0")
# Android explains the full screen the first time.
shell("settings put secure immersive_mode_confirmations confirmed")
adb("logcat", "-b", "all", "-c")
for f in [
    opens_a_link, blocks_ads, keeps_a_favorite, refuses_traps, asks_for_the_position, follows_links,
    shows_the_menu_of_a_link, finds_words, downloads, opens_a_new_tab, lists_the_tabs, shows_the_settings,
    shows_the_history, forgets_private_tabs, plays_videos, keeps_passwords, reads_articles, hides_elements,
    translates_pages, shows_the_tools, shows_more_settings, explains_errors, comes_back, turns, locks_a_space,
]:  # fmt: skip
    step(f)
crashes = [c for c in adb("logcat", "-b", "crash", "-d").splitlines() if c.strip()]
(pictures / "crashes.txt").write_text("\n".join(crashes))
(pictures / "log.txt").write_text(adb("logcat", "-d"))
if any(app in c for c in crashes):
    failed.append("crashes")
    print("\n".join(crashes[:60]))
print("FAILED: " + ", ".join(failed) if failed else "All is well")
sys.exit(bool(failed))
