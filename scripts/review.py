"""GenDock's review film, in Vietnamese: every tab and GenDock's own features,
drawn by the app's own code with made-up content, like the README's film.

    python scripts/review.py        (needs Pillow, numpy and ffmpeg; takes some minutes)
    python scripts/review.py stills (only the stills, SRT and script)
    python scripts/review.py readme (the README's quick film in English: docs/pictures/film.webp)

It writes into dist/review/:
- GenDock-review-film.mp4  1920x1080, 30 fps, silent (the voice is added later)
- GenDock-review-film.srt  what is said, and when: the voice starts at 0:00
- kich-ban.md              the same as a script to read
- stills/                  one picture of each scene

The tests `review_...` (src/review) and `picture_...` draw everything with
NP_LANG=vi; this moves it over a made-up wallpaper, like scripts/film.py.
"""
import math
import os
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

from pictures import ROOT, S, TINT, drawings, floating, hanging, wallpaper
from film import arrow, ease, faded, spring

W, H = 960, 540  # DIP; at S = 2, 1920 x 1080
FPS = 30
FONT, BOLD = "segoeui.ttf", "seguisb.ttf"
OUT = os.path.join(ROOT, "dist", "review")
PANELS = ["music", "search", "ai", "calendar", "todo", "notes", "widgets", "market", "wallpapers", "tools", "shelf", "taskmgr", "screentime", "clipboard", "notifications", "controls"]
CLOSED = (160, 30, 15, 8)  # width, height, radius, shoulder (DIP)
NEW = "MỚI"
TEAL = (0x2E, 0xC4, 0xB6)

# The film, scene by scene: what is shown, the words on screen, and what is said.
# kind: intro, tab, type, popup, shelf, dock, settings, outro.
SCENES = [
    dict(kind="intro", dur=6.0,
         say="Đây là GenDock: Dynamic Island và thanh dock cho Windows 11. Nhẹ, miễn phí và có mã nguồn mở."),
    dict(kind="tab", tab="music", shots=["review-music"], text="Rê chuột lên là Dynamic Island mở ra",
         say="Đưa chuột lên mép trên màn hình, Dynamic Island mở ra. Bài hát đang phát hiện ở đây, có cả lời bài hát."),
    dict(kind="tab", tab="calendar", shots=["review-calendar", "review-calendar-tet"], text="Lịch âm, can chi và ngày lễ Việt Nam", new=True,
         say="Lịch có ngày âm, can chi và ngày lễ Việt Nam. Mùng Một Tết Đinh Mùi là thứ Bảy, sáu tháng Hai."),
    dict(kind="type", tab="calendar", shots="review-calendar-gio", text="Ngày giỗ theo lịch âm, năm nào cũng nhắc", new=True,
         say="Gõ ngày giỗ theo lịch âm, rồi nhấn Enter. Năm nào GenDock cũng tự nhắc trước một ngày."),
    dict(kind="type", tab="calendar", shots="review-calendar-call", text="Nhắc việc bằng lời của bạn",
         say="Muốn được nhắc việc, cứ gõ tự nhiên, kèm giờ hẹn."),
    dict(kind="tab", tab="todo", shots=["review-todo"], text="Việc cần làm",
         say="Việc cần làm: việc nào quá hạn thì hiện màu đỏ."),
    dict(kind="tab", tab="notes", shots=["review-notes"], text="Ghi chú tự lưu",
         say="Ghi chú thì tự lưu, không cần bấm gì."),
    dict(kind="tab", tab="widgets", shots=["review-widgets"], text="Thời tiết, ổ đĩa, hẹn giờ",
         say="Tiện ích có thời tiết, dung lượng ổ đĩa và đồng hồ hẹn giờ."),
    dict(kind="tab", tab="market", shots=["tab-market"], text="Giá vàng, tỷ giá, giá xăng", new=True,
         say="Tab Giá cả cho xem giá vàng, tỷ giá và giá xăng dầu hôm nay."),
    dict(kind="tab", tab="wallpapers", shots=["tab-wallpapers"], text="Hình nền theo chủ đề",
         say="Đổi hình nền theo chủ đề, chỉ một cú bấm."),
    dict(kind="tab", tab="tools", shots=["review-tools"], text="Chụp màn hình, đổi định dạng tệp",
         say="Công cụ để chụp màn hình và đổi định dạng ảnh, video, tài liệu."),
    dict(kind="shelf", tab="shelf", text="Kệ tệp: thả vào, kéo ra nơi khác",
         say="Kéo tệp thả lên Dynamic Island, sang thư mục khác rồi kéo ra."),
    dict(kind="tab", tab="taskmgr", shots=["tab-taskmgr"], text="Quản lý tác vụ",
         say="Quản lý tác vụ cho biết ứng dụng nào đang làm máy chậm."),
    dict(kind="tab", tab="screentime", shots=["review-screentime"], text="Thời gian sử dụng",
         say="Thời gian sử dụng: hôm nay và bảy ngày qua, mỗi ứng dụng bao lâu."),
    dict(kind="tab", tab="clipboard", shots=["review-clipboard"], text="Bảng nhớ tạm",
         say="Bảng nhớ tạm giữ những gì bạn đã sao chép, để dán lại lúc cần."),
    dict(kind="tab", tab="ai", shots=["tab-ai"], text="Trợ lý AI một chạm",
         say="ChatGPT, Gemini và các trợ lý AI khác chỉ cách một cú bấm."),
    dict(kind="tab", tab="controls", shots=["tab-controls"], text="Điều khiển nhanh",
         say="Điều khiển nhanh: âm lượng, độ sáng, Wi-Fi và Bluetooth."),
    dict(kind="tab", tab="search", shots=["review-search"], text="Tìm kiếm: Alt + Space",
         say="Nhấn Alt cùng phím cách để tìm ứng dụng và tệp."),
    dict(kind="tab", tab="notifications", shots=["review-notifications"], text="Thông báo",
         say="Thông báo của Windows cũng gom về đây."),
    dict(kind="popup", shots=["review-popup-zalo", "review-popup-messenger"], text="Tin nhắn Zalo, Messenger: ai nhắn, nhắn gì", new=True,
         say="Có tin nhắn Zalo hay Messenger, Dynamic Island hiện luôn ai nhắn và nhắn gì."),
    dict(kind="popup", shots=["review-popup-timer", "review-popup-reminder"], text="Hết giờ, đến hẹn: báo ngay",
         say="Hết giờ hẹn hay đến lúc nhắc việc, GenDock báo ngay."),
    dict(kind="dock", text="Thanh dock trong mờ",
         say="Thanh dock trong mờ thay cho thanh tác vụ, biểu tượng phóng to khi rê chuột."),
    dict(kind="sets", text="Bộ ứng dụng: một lần bấm, mở cả bộ", new=True,
         say="Lưu các ứng dụng đang mở thành một bộ. Lần sau, một lần bấm là mở cả bộ."),
    dict(kind="settings",
         pages=["settings-general", "settings-appearance", "settings-taskbar", "settings-tabs", "settings-calendar", "settings-data"],
         say="Trong Cài đặt, bạn chọn màu, kích thước, vị trí thanh dock, bật tắt từng tab và lịch âm."),
    dict(kind="outro", dur=6.0,
         say="GenDock miễn phí. Tải về tại github chấm com, tientv2026, GenDock."),
]
# The README's film: the same, quick, in English and without words to say.
QUICK = 2.0
README = [
    dict(kind="intro", dur=2.6),
    dict(kind="tab", tab="music", shots=["tab-music"], text="Point at the notch. It opens.", dur=3.0),
    dict(kind="type", tab="calendar", shots="film-calendar", text="Type a reminder in your own words", dur=5.4),
    dict(kind="tab", tab="calendar", shots=["review-calendar-tet"], text="Lunar dates and Vietnam's holidays", new=True, dur=2.8),
    dict(kind="tab", tab="todo", shots=["tab-todo"], text="To-dos", dur=QUICK),
    dict(kind="tab", tab="notes", shots=["tab-notes"], text="Notes", dur=QUICK),
    dict(kind="tab", tab="widgets", shots=["tab-widgets"], text="Weather, drives and a timer", dur=QUICK),
    dict(kind="tab", tab="market", shots=["tab-market"], text="Gold, exchange rates and fuel prices", new=True, dur=2.6),
    dict(kind="tab", tab="wallpapers", shots=["tab-wallpapers"], text="Wallpapers", dur=QUICK),
    dict(kind="tab", tab="tools", shots=["tab-tools"], text="Screenshots and file conversion", dur=QUICK),
    dict(kind="shelf", tab="shelf", text="Drop files on it, take them out anywhere", dur=6.0),
    dict(kind="tab", tab="taskmgr", shots=["tab-taskmgr"], text="Task Manager", dur=QUICK),
    dict(kind="tab", tab="screentime", shots=["tab-screentime"], text="Screen time", dur=QUICK),
    dict(kind="tab", tab="clipboard", shots=["tab-clipboard"], text="Clipboard history", dur=QUICK),
    dict(kind="tab", tab="ai", shots=["tab-ai"], text="AI, one click away", dur=QUICK),
    dict(kind="tab", tab="controls", shots=["tab-controls"], text="Quick Controls", dur=QUICK),
    dict(kind="tab", tab="search", shots=["tab-search"], text="Search with Alt+Space", dur=QUICK),
    dict(kind="tab", tab="notifications", shots=["tab-notifications"], text="Notifications", dur=QUICK),
    dict(kind="popup", shots=["review-popup-zalo", "review-popup-messenger"], text="Chat messages: who wrote, and what", new=True, dur=5.0),
    dict(kind="dock", text="And a glass dock for your apps", dur=5.0),
    dict(kind="sets", text="Sets: several apps with one click", new=True, dur=4.0),
    dict(kind="settings", pages=["settings-general", "settings-appearance", "settings-taskbar", "settings-tabs"], dur=6.0),
    dict(kind="outro", dur=3.0),
]
RATE = 3.4  # syllables a second, read calmly


def font(name, dip):
    return ImageFont.truetype(name, round(dip * S))


def length(scene):
    """As long as its words take, and a moment more; at least what it shows."""
    if "say" not in scene:
        return scene["dur"]
    words = len(scene["say"].split())
    least = {"type": 7.0, "popup": 6.5, "shelf": 6.5, "dock": 6.0, "sets": 6.0, "settings": 11.0}.get(scene["kind"], 4.5)
    return max(scene.get("dur", 0), least, words / RATE + 1.1)


def timeline(scenes=SCENES):
    t = 0.0
    for s in scenes:
        s["at"], s["len"] = t, length(s)
        t += s["len"]
    return t


def tab_centres(img):
    """The x of each tab's icon in a drawn tab (px): the bright clusters of its top row."""
    a = np.asarray(img)
    row = a[8 * S:34 * S, :, :]
    lit = ((row[:, :, 3] > 120) & (row[:, :, :3].max(axis=2) > 150)).any(axis=0)
    out, start = [], None
    for x, on in enumerate(list(lit) + [False]):
        if on and start is None:
            start = x
        elif not on and start is not None:
            if x - start > 4:
                out.append((start + x) / 2)
            start = None
    return out


def ssml_free(text):
    return text.replace("  ", " ")


class Review:
    def __init__(self, made, scenes=None, english=False):
        self.made = made
        self.scenes = scenes or SCENES
        self.english = english
        self.new = "NEW" if english else NEW
        self.back = wallpaper(W * S, H * S)
        glass = self.back.filter(ImageFilter.GaussianBlur(30 * S))
        self.glass = Image.blend(glass, Image.new("RGB", glass.size, TINT[:3]), TINT[3] / 255)
        self.arrow = arrow()
        some = made["review-music"]
        self.open_size = (some.width // S, some.height // S, 28, 14)
        centres = tab_centres(some)
        self.tabs = {name: c / S for name, c in zip(PANELS, centres)} if len(centres) == len(PANELS) else {}
        if not self.tabs:
            print(f"review: {len(centres)} tab icons found, not {len(PANELS)}; the pointer goes to the middle", file=sys.stderr)
        self.cards = {}
        self.photo = self.dragged(made["review-shelf-one"])
        timeline(self.scenes)
        self.changes = self.sizes()

    # --- pieces ---------------------------------------------------------------

    def caption(self, text, new):
        key = (text, new)
        if key not in self.cards:
            f, tag_f = font(BOLD, 26), font(BOLD, 14)
            img = Image.new("RGBA", (W * S, 64 * S))
            d = ImageDraw.Draw(img)
            tw = d.textlength(text, font=f)
            tag_w = (d.textlength(self.new, font=tag_f) + 18 * S) if new else 0
            x = (img.width - tw - (tag_w + 12 * S if new else 0)) / 2
            y = img.height // 2
            d.text((x, y), text, font=f, fill=(0, 0, 0, 160), anchor="lm")
            img = img.filter(ImageFilter.GaussianBlur(6 * S))
            d = ImageDraw.Draw(img)
            d.text((x, y), text, font=f, fill="white", anchor="lm")
            if new:
                tx = x + tw + 12 * S
                d.rounded_rectangle([tx, y - 12 * S, tx + tag_w, y + 12 * S], 12 * S, fill=TEAL + (255,))
                d.text((tx + tag_w / 2, y), self.new, font=tag_f, fill=(8, 30, 34, 255), anchor="mm")
            self.cards[key] = img
        return self.cards[key]

    def words(self, text, f, colour="white"):
        img = Image.new("RGBA", (W * S, 70 * S))
        at = (img.width // 2, img.height // 2)
        ImageDraw.Draw(img).text(at, text, font=f, fill=(0, 0, 0, 150), anchor="mm")
        img = img.filter(ImageFilter.GaussianBlur(5 * S))
        ImageDraw.Draw(img).text(at, text, font=f, fill=colour, anchor="mm")
        return img

    def dragged(self, drawn):
        tile = drawn.crop((16 * S, 80 * S, 112 * S, 161 * S))
        card = Image.new("RGBA", tile.size, (52, 46, 74, 235))
        card.alpha_composite(tile)
        card.putalpha(floating(card.width, card.height, 10 * S))
        return card

    def on_glass(self, img, shape, at):
        n = 8
        small = Image.new("L", (img.width // n, img.height // n))
        small.paste(shape.resize((max(1, shape.width // n), max(1, shape.height // n))), (at[0] // n, at[1] // n + S))
        shadow = small.filter(ImageFilter.GaussianBlur(14 * S / n)).point(lambda v: int(v * 0.35)).resize(img.size, Image.BICUBIC)
        img.paste((0, 0, 0), mask=shadow)
        mask = Image.new("L", img.size)
        mask.paste(shape, at)
        img.paste(self.glass, mask=mask)

    # --- what the island is at a time ------------------------------------------

    def sizes(self):
        """When the island changes size, and to what: [(time, size, scene)]."""
        out = []
        for s in self.scenes:
            at, kind = s["at"], s["kind"]
            if kind in ("tab", "type", "shelf"):
                out.append((at, self.open_size, s))
            elif kind == "popup":
                half = s["len"] / 2
                for (a, shot) in [(0.4, 0), (half + 0.4, 1)]:
                    d = self.made[s["shots"][shot]]
                    out.append((at + a, (d.width // S, d.height // S, 28, 12), s))
                    out.append((at + a + half - 0.9, CLOSED, s))
            else:
                out.append((at, CLOSED, s))
        changes, last = [], CLOSED
        for t, size, s in [(0.0, CLOSED, self.scenes[0])] + out:
            if size != last or not changes:
                changes.append((t, size, last))
                last = size
        return changes

    def island_state(self, t):
        """(size now heading to, size before, when it changed, what it shows)."""
        changes = [c for c in self.changes if c[0] <= t]
        changed, size, before = changes[-1]
        scene, i = self.scene_at(t)
        local = t - scene["at"]
        shown = self.content(scene, local)
        if shown and i > 0 and local < 0.2:
            old = self.content(self.scenes[i - 1], self.scenes[i - 1]["len"])
            if old and old[0][0] != shown[0][0] and self.scenes[i - 1]["kind"] != "popup":
                shown = old + [(shown[0][0], ease(local / 0.2))]
        return size, before, changed, shown

    def content(self, scene, local):
        kind = scene["kind"]
        if kind == "tab":
            shots = scene["shots"]
            k = min(len(shots) - 1, int(local / (scene["len"] / len(shots))))
            return [(shots[k], 1.0)]
        if kind == "type":
            base = scene["shots"]
            n = max(int(name.rsplit("-", 1)[1]) for name in self.made if name.startswith(base + "-"))
            typing_from, typing_to, enter = 0.9, 3.6, 4.4
            if local < typing_from:
                i = 0
            elif local < typing_to:
                i = round((local - typing_from) / (typing_to - typing_from) * (n - 1))
            elif local < enter:
                i = n - 1
            else:
                i = n
            return [(f"{base}-{i:03}", 1.0)]
        if kind == "shelf":
            if local < 1.4:
                return [("tab-shelf", 1.0)]
            if local < 3.3:
                return [("review-shelf-over", 1.0)]
            if local < 4.8:
                return [("review-shelf-one", 1.0)]
            return [("review-shelf", 1.0)]
        if kind == "popup":
            return [(scene["shots"][0 if local < scene["len"] / 2 else 1], 1.0)]
        return []

    def scene_at(self, t):
        for i, s in enumerate(self.scenes):
            if t < s["at"] + s["len"]:
                return s, i
        return self.scenes[-1], len(self.scenes) - 1

    # --- drawing -----------------------------------------------------------------

    def island(self, img, t):
        size, prev, changed, shown = self.island_state(t)
        k = spring(t - changed) if t > 0.05 else 1.0
        w, h, r, s = (round((a + (b - a) * k) * S) for a, b in zip(prev, size))
        shape = hanging(w, h, r, s)
        x = (img.width - shape.width) // 2
        self.on_glass(img, shape, (x, 0))
        layer = Image.new("RGBA", shape.size)
        settle = 1.0 if prev == size else ease((t - changed - 0.1) / 0.2)
        if size == CLOSED:
            pics = [("closed", settle)]
        else:
            pics = [(name, strength * settle) for name, strength in shown]
            if prev == CLOSED:
                pics.insert(0, ("closed", 1 - ease((t - changed) / 0.1)))
        for name, strength in pics:
            picture = self.made.get(name)
            if picture is not None and strength > 0.01:
                layer.paste(faded(picture, strength), ((layer.width - picture.width) // 2, 0))
        alpha = np.minimum(np.asarray(layer.getchannel("A")), np.asarray(shape))
        layer.putalpha(Image.fromarray(alpha))
        img.paste(layer, (x, 0), layer)

    def dock(self, img, t):
        scene, _ = self.scene_at(t)
        local = t - scene["at"]
        if scene["kind"] == "dock":
            along = min(1, max(0, (local - 1.0) / 3.2))
            drawn = self.made[f"film-dock-{round(along * 43):03}"]
            grown = ease(min(along * 43, 43 - along * 43) / 4)
        elif scene["kind"] == "sets":
            drawn = self.made["review-dock-set-over" if 1.4 < local < scene["len"] - 0.6 else "review-dock-set"]
            grown = 1.0 if 1.4 < local < scene["len"] - 0.6 else 0.0
        else:
            drawn, grown = self.made["dock"], 0.0
        h = round((48 + 10 * grown) * S)
        shape = floating(drawn.width, h, 14 * S)
        x, bottom = (img.width - drawn.width) // 2, img.height - 8 * S
        self.on_glass(img, shape, (x, bottom - h))
        img.paste(drawn, (x, bottom - drawn.height), drawn)

    def settings(self, img, t):
        scene, _ = self.scene_at(t)
        if scene["kind"] != "settings":
            return
        local = t - scene["at"]
        k = ease(local / 0.4) * ease((scene["len"] - local) / 0.4)
        if k <= 0.01:
            return
        pages = scene["pages"]
        each = (scene["len"] - 0.6) / len(pages)
        i = min(len(pages) - 1, int(max(0, local - 0.3) / each))
        page = self.made[pages[i]]
        scale = 430 * S / page.height
        win = page.resize((round(page.width * scale), round(page.height * scale)), Image.LANCZOS)
        win.putalpha(floating(win.width, win.height, 8 * S))
        layer = Image.new("RGBA", img.size)
        at = ((img.width - win.width) // 2, 42 * S)
        shadow = Image.new("L", img.size)
        shadow.paste(255, (at[0], at[1] + 10 * S, at[0] + win.width, at[1] + win.height + 10 * S))
        shadow = shadow.resize((img.width // 8, img.height // 8)).filter(ImageFilter.GaussianBlur(3)).resize(img.size).point(lambda v: int(v * 0.45))
        layer.paste((0, 0, 0, 255), mask=shadow)
        layer.alpha_composite(win, at)
        layer = faded(layer, k)
        img.paste(layer, (0, 0), layer)

    def title(self, img, t):
        """The first and last scenes: the logo and the name."""
        scene, _ = self.scene_at(t)
        if scene["kind"] not in ("intro", "outro"):
            return
        local = t - scene["at"]
        k = ease((local - 0.3) / 0.5) * ease((scene["len"] - local) / 0.5) if scene["kind"] == "outro" else ease((local + 0.2) / 0.5) * ease((scene["len"] - local) / 0.5)
        if k <= 0.01:
            return
        logo = Image.open(os.path.join(ROOT, "package", "content", "Assets", "logo.png")).convert("RGBA").resize((92 * S, 92 * S), Image.LANCZOS)
        layer = Image.new("RGBA", img.size)
        layer.paste(logo, ((img.width - logo.width) // 2, 120 * S), logo)
        layer.alpha_composite(self.words("GenDock", font(BOLD, 54)), (0, 214 * S))
        if self.english:
            lines = [("A Dynamic Island and a glass dock for Windows 11", font(FONT, 25), "white"), ("Free and open source. One small download.", font(FONT, 19), (220, 214, 235))]
            if scene["kind"] == "outro":
                lines = [("Free and open source", font(BOLD, 26), "white"), ("github.com/tientv2026/GenDock", font(BOLD, 22), TEAL)]
        elif scene["kind"] == "intro":
            lines = [("Dynamic Island và thanh dock cho Windows 11", font(FONT, 25), "white"), ("Miễn phí · Mã nguồn mở · Nhẹ chưa tới 5 MB", font(FONT, 19), (220, 214, 235))]
        else:
            lines = [("Tải miễn phí", font(BOLD, 26), "white"), ("github.com/tientv2026/GenDock", font(BOLD, 22), TEAL)]
        for n, (text, f, colour) in enumerate(lines):
            layer.alpha_composite(self.words(text, f, colour), (0, (268 + 38 * n) * S))
        layer = faded(layer, k)
        img.paste(layer, (0, 0), layer)

    def words_on_screen(self, img, t):
        scene, _ = self.scene_at(t)
        if "text" not in scene:
            return
        local = t - scene["at"]
        k = ease((local - 0.5) / 0.3) * ease((scene["len"] - 0.2 - local) / 0.3)
        if k <= 0.01:
            return
        card = faded(self.caption(scene["text"], scene.get("new", False)), k)
        y = 300 if scene["kind"] in ("tab", "type", "shelf") else (100 if scene["kind"] in ("popup", "dock", "sets") else 476)
        if scene["kind"] in ("dock", "sets"):
            y = 380
        img.paste(card, (0, y * S), card)

    def pointer(self, t):
        """Where the pointer is (DIP), and whether a picture is carried."""
        scene, i = self.scene_at(t)
        local = t - scene["at"]
        kind = scene["kind"]
        rest = (690.0, 330.0)
        ox = (W - self.open_size[0]) / 2
        if kind in ("tab", "type"):
            tab = (ox + self.tabs.get(scene["tab"], self.open_size[0] / 2), 21.0)
            inside = (W / 2 + 80, 170.0) if kind == "tab" else (W / 2 - 140, 232.0)
            before = self.pointer(scene["at"] - 0.001)[0] if i > 0 else rest
            if local < 0.6:
                return glide(before, tab, local / 0.6), False
            if local < 1.0:
                return tab, False
            return glide(tab, inside, (local - 1.0) / 0.7), False
        if kind == "shelf":
            start, island = (190.0, 400.0), (W / 2 - 60, 150.0)
            if local < 1.2:
                return glide(self.pointer(scene["at"] - 0.001)[0], start, local / 1.2), False
            if local < 3.2:
                return glide(start, island, (local - 1.6) / 1.4), local >= 1.4
            return glide(island, (W / 2 + 150, 200.0), (local - 3.6) / 0.8), False
        if kind == "dock":
            dock_w = self.made["dock"].width / S
            x0 = (W - dock_w) / 2
            along = min(1, max(0, (local - 1.0) / 3.2))
            if local < 1.0:
                return glide(rest, (x0 + dock_w * 0.08, H - 34), local), False
            return (x0 + dock_w * (0.08 + 0.6 * along), H - 34), False
        if kind == "sets":
            d = self.made["review-dock-set"].width / S
            target = ((W - d) / 2 + d * 0.51, H - 34)  # the set's button: SET_AT in src/review/dock.rs
            return glide((W / 2, H - 34), target, (local - 0.2) / 1.2), False
        return rest, False

    def frame(self, t):
        img = self.back.copy()
        scene, _ = self.scene_at(t)
        self.dock(img, t)
        self.island(img, t)
        self.settings(img, t)
        self.title(img, t)
        self.words_on_screen(img, t)
        (x, y), carried = self.pointer(t)
        if carried:
            img.paste(self.photo, (round((x - 70) * S), round((y - 40) * S)), self.photo)
        if scene["kind"] not in ("intro", "outro", "settings"):
            img.paste(self.arrow, (round((x - 2) * S), round((y - 2) * S)), self.arrow)
        return img


def glide(a, b, k):
    k = ease(k)
    return a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k


def stamp(t):
    ms = round(t * 1000)
    return f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02},{ms % 1000:03}"


def subtitles(total):
    """One line a scene, from its start (the first at 0:00) to just before the next."""
    lines, script = [], ["# GenDock: video review dạng phim vẽ, kịch bản lồng tiếng", "",
                         "*Mốc là lúc bắt đầu đọc. Câu đầu đọc ngay từ giây 0, không để khoảng lặng ở đầu file âm thanh. Đọc khoảng 3,4 tiếng mỗi giây.*", ""]
    for n, s in enumerate(SCENES):
        start = 0.0 if n == 0 else s["at"] + 0.25
        end = (SCENES[n + 1]["at"] + 0.15) if n + 1 < len(SCENES) else total - 0.2
        lines.append(f"{n + 1}\n{stamp(start)} --> {stamp(end)}\n{ssml_free(s['say'])}\n")
        mm, ss = divmod(int(start), 60)
        script.append(f"**{mm:02}:{ss:02}** {s['say']}")
        script.append("")
    return "\n".join(lines), "\n".join(script)


def readme():
    """docs/pictures/film.webp and dist/film.mp4: the quick film in English."""
    # One at a time: some tests switch the app's language while they run.
    made = drawings("review_", "picture_", "film_dock", "film_calendar", more=("--test-threads=1",))
    total = timeline(README)
    film = Review(made, README, english=True)
    size = f"{W * S}x{H * S}"
    fps = 20
    run = lambda *how: subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", size, "-r", str(fps), "-i", "-", *how], stdin=subprocess.PIPE)
    os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
    mp4 = run("-vf", "scale=1920:-2", "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p", "-movflags", "+faststart", os.path.join(ROOT, "dist", "film.mp4"))
    webp = run("-vf", "scale=900:-1:flags=lanczos", "-c:v", "libwebp_anim", "-quality", "85", "-compression_level", "6", "-loop", "0", os.path.join(ROOT, "docs", "pictures", "film.webp"))
    for i in range(round(total * fps)):
        raw = film.frame(i / fps).tobytes()
        for to in (mp4, webp):
            to.stdin.write(raw)
    for to in (mp4, webp):
        to.stdin.close()
        if to.wait() != 0:
            raise SystemExit("ffmpeg failed")
    print(f"README film: {total:.1f} s")


def main():
    if sys.argv[1:] == ["readme"]:
        return readme()
    made = drawings("review_", "picture_", "film_dock", lang="vi", more=("--skip", "picture_settings_languages", "--skip", "picture_music_long"))
    total = timeline()
    film = Review(made)
    os.makedirs(os.path.join(OUT, "stills"), exist_ok=True)
    srt, script = subtitles(total)
    with open(os.path.join(OUT, "GenDock-review-film.srt"), "w", encoding="utf-8") as f:
        f.write(srt)
    with open(os.path.join(OUT, "kich-ban.md"), "w", encoding="utf-8") as f:
        f.write(script)
    for n, s in enumerate(SCENES):
        film.frame(s["at"] + min(s["len"] - 0.3, 2.4)).save(os.path.join(OUT, "stills", f"{n:02}-{s['kind']}.png"))
    if sys.argv[1:] == ["stills"]:
        return
    size = f"{W * S}x{H * S}"
    mp4 = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", size, "-r", str(FPS), "-i", "-",
                            "-f", "lavfi", "-i", "anullsrc=channel_layout=stereo:sample_rate=48000",
                            "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-preset", "slow", "-crf", "18", "-pix_fmt", "yuv420p",
                            "-c:a", "aac", "-b:a", "128k", "-t", f"{total:.3f}", "-movflags", "+faststart",
                            os.path.join(OUT, "GenDock-review-film.mp4")], stdin=subprocess.PIPE)
    for i in range(round(total * FPS)):
        mp4.stdin.write(film.frame(i / FPS).tobytes())
    mp4.stdin.close()
    if mp4.wait() != 0:
        raise SystemExit("ffmpeg failed")
    print(f"review film: {total:.1f} s, {len(SCENES)} scenes, into {OUT}")


if __name__ == "__main__":
    main()
