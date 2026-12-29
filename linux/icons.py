"""Makes `assets/icons.woff2`: the icons that the pages of Lys use, at the places where the font of Windows has them.

They come from Fluent System Icons, by Microsoft, under the MIT license (`assets/icons.LICENSE`). To make the file again:
  pip install fonttools brotli && npm pack @fluentui/react-icons && tar xzf fluentui-react-icons-*.tgz
  python3 icons.py package/lib-cjs/utils/fonts
"""

import json
import pathlib
import sys

from fontTools import subset
from fontTools.merge import Merger
from fontTools.ttLib import TTFont

ICONS = """
E708 WeatherMoon E70D ChevronDown E70E ChevronUp E70F Edit E710 Add E711 Dismiss E712 MoreHorizontal E713 Settings
E714 Video E716 People E718 Pin E71B Link E71D AppsList E71F ZoomOut E720 Mic E721 Search E722 Camera E724 Send
E727 EyeOff E72A ArrowRight E72B ArrowLeft E72C ArrowClockwise E72D Share E72E LockClosed E734 Star E736 BookOpen
E73E Checkmark E73F ArrowMinimize E740 ArrowMaximize E74A ArrowUp E74B ArrowDown E74D Delete E750 Backspace
E753 Cloud E75C Eraser E75D WindowHeaderHorizontal E762 MultiselectLtr E765 Keyboard E767 Speaker2 E768 Play
E769 Pause E76B ChevronLeft E76C ChevronRight E76D Pen E76F ReOrderDotsVertical E774 Globe E777 ArrowSync E77B Person
E787 CalendarLtr E790 Color E7A6 ArrowRedo E7A7 ArrowUndo E7B3 Eye E7B8 Box E7BA Warning E7BC TextBulletListLtr
E7BE HatGraduation E7BF Cart E7C2 ArrowMove E7C3 Document E7C4 TabDesktop E7C9 CursorClick E7E6 Highlight
E7F0 ClosedCaption E7F4 Desktop E7FC Games E80F Home E81C History E821 Briefcase E823 Clock E838 FolderOpen
E83F Battery5 E893 Next E895 ArrowSync E896 ArrowDownload E898 ArrowUpload E8A3 ZoomIn E8A5 DocumentText E8A7 Open
E8A9 Grid E8AC Rename E8B5 ArrowImport E8B7 Folder E8B9 Image E8BD Chat E8BF CalendarToday E8C0 CalendarWeekStart
E8C8 Copy E8CB ArrowSort E8D2 TextFont E8D6 MusicNote2 E8D7 Key E8E5 Open E8EC Tag E8EF Calculator E8F1 Library
E8F4 FolderAdd E8F8 Cookies E8FB Checkmark E90D PanelRight E916 Timer E91B Image E929 Circle E943 Code E946 Info
E950 DeveloperBoard E968 Router E977 Laptop E9D9 Pulse E9E9 Options EA18 Shield EA86 PuzzlePiece EA8F Alert
EA90 DocumentPdf EA99 Broom EB51 Heart EB55 BatteryCharge ECAA AppGeneric ED1A EyeOff F012 FolderZip
E706 WeatherSunny E71A Stop E793 DarkTheme E82D BookOpen E892 Previous E8A0 PanelLeftContract E8E7 FontDecrease E8E8 FontIncrease
F2B7 LocalLanguage F57C DesignIdeas
""".split()

folder, here = pathlib.Path(sys.argv[1]), pathlib.Path(__file__).parent


def part(style, wanted):
    """The font of a style with only these icons, given as a place and a name."""
    known = json.loads((folder / f"FluentSystemIcons-{style}.json").read_text())
    font = TTFont(folder / f"FluentSystemIcons-{style}.ttf")
    places = {}
    for place, name in wanted:
        # The font of Windows is drawn for sixteen or twenty units.
        found = next((known[f"{name}{size}{style}"] for size in (20, 24, 16) if f"{name}{size}{style}" in known), None)
        if found is None:
            raise SystemExit(f"No icon named {name}")
        places[int(place, 16)] = found
    options = subset.Options(layout_features=[], name_IDs=[], notdef_outline=True, hinting=False)
    s = subset.Subsetter(options)
    s.populate(unicodes=set(places.values()))
    s.subset(font)
    names = font.getBestCmap()
    for table in font["cmap"].tables:
        table.cmap = {place: names[found] for place, found in places.items()}
    path = pathlib.Path(f"/tmp/lys-icons-{style}.ttf")
    font.save(path)
    return str(path)


pairs = list(zip(ICONS[::2], ICONS[1::2]))
font = Merger().merge([part("Regular", pairs), part("Filled", [("E735", "Star")])])
font.flavor = "woff2"
font.save(here / "assets/icons.woff2")
print(len(font.getBestCmap()), "icons")
