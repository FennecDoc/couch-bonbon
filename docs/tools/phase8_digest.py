from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys


OUT = sys.argv[1]
SHOTS = "docs/screenshots/phase-8/"

CI = sys.argv[2] if len(sys.argv) > 2 else "pending"
L = "/usr/share/fonts/truetype/liberation/"
pdfmetrics.registerFont(TTFont("Sans", L + "LiberationSans-Regular.ttf"))
pdfmetrics.registerFont(TTFont("Sans-Bold", L + "LiberationSans-Bold.ttf"))
pdfmetrics.registerFont(TTFont("Mono", L + "LiberationMono-Regular.ttf"))
pdfmetrics.registerFontFamily("Sans", normal="Sans", bold="Sans-Bold")

INK = colors.HexColor("#1d2330")
ACCENT = colors.HexColor("#c77d0a")
MUTED = colors.HexColor("#5b6272")
RULE = colors.HexColor("#d9dce3")
TINT = colors.HexColor("#f4f5f8")

title = ParagraphStyle("t", fontName="Sans-Bold", fontSize=19, leading=23, textColor=INK)
sub = ParagraphStyle("s", fontName="Sans", fontSize=9.5, leading=13, textColor=MUTED)
h = ParagraphStyle("h", fontName="Sans-Bold", fontSize=11.5, leading=15, textColor=ACCENT, spaceBefore=7, spaceAfter=3)
body = ParagraphStyle("b", fontName="Sans", fontSize=8.8, leading=11.8, textColor=INK)
small = ParagraphStyle("sm", parent=body, fontSize=8.2, leading=10.8)
cell = ParagraphStyle("c", parent=body, fontSize=8.2, leading=10.6)
cellb = ParagraphStyle("cb", parent=cell, fontName="Sans-Bold")
code = ParagraphStyle("code", fontName="Mono", fontSize=8, leading=10.4, textColor=INK, backColor=TINT,
                      borderPadding=(4, 5, 4, 5), leftIndent=5, rightIndent=5, spaceBefore=3, spaceAfter=6)
bullet = ParagraphStyle("bl", parent=body, leftIndent=11, bulletIndent=2, spaceAfter=1.5)
sbullet = ParagraphStyle("sbl", parent=small, leftIndent=10, bulletIndent=1, spaceAfter=1.5)


def P(t, s=body):
    return Paragraph(t, s)


def bullets(items, style=bullet):
    return [Paragraph(i, style, bulletText="•") for i in items]


def table(rows, widths, header=True):
    data = [[P(c, cellb if (header and r == 0) else cell) for c in row] for r, row in enumerate(rows)]
    t = Table(data, colWidths=widths, hAlign="LEFT")
    st = [
        ("VALIGN", (0, 0), (-1, -1), "TOP"),
        ("LINEBELOW", (0, 0), (-1, -1), 0.4, RULE),
        ("TOPPADDING", (0, 0), (-1, -1), 2.5),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 2.5),
        ("LEFTPADDING", (0, 0), (-1, -1), 4),
        ("RIGHTPADDING", (0, 0), (-1, -1), 4),
    ]
    if header:
        st += [("BACKGROUND", (0, 0), (-1, 0), TINT)]
    t.setStyle(TableStyle(st))
    return t


W = A4[0] - 32 * mm
capst = ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4)


def shot(name, width, caption):
    return [Image(SHOTS + name, width=width, height=width * 720 / 1280), Spacer(1, 1), P(caption, capst), Spacer(1, 4)]


s = []
s.append(P("Couch Bonbon — Phase 8 Digest", title))
s.append(P("Installing games from the launcher  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-8/install-from-launcher</font>  ·  from “make installing feel like a finished product”", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 8 is built and checked in the build environment, <b>ready for your approval</b>. "
                   f"CI (Linux and Windows): <b>{CI}</b>. Double-clicking in Windows Explorer itself can only be tried on "
                   "the laptop (see the last section).", body)]],
               colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Add games</b>", "The last tile in the library row. You choose where to look: Downloads, Desktop, recent folders, "
     "drives and USB sticks. Open folders with Confirm and go up with Back. Each <font name='Mono'>.couch</font> file "
     "shows its cover, version, size and status: <b>New</b>, <b>Update from 1.0.0 to 1.2.0</b>, <b>Reinstall</b>, or "
     "why it can't be installed (damaged, an older version, needs a newer Couch Bonbon, not for this computer…)."],
    ["<b>Install</b>", "A confirmation, then a copy with a progress bar (Cancel leaves nothing behind). The copy is "
     "checked again before it joins the library. The new game is focused when you return. An update keeps the old "
     "version playable until the new one is ready."],
    ["<b>Remove</b>", "The left face button on a game opens <b>Game options → Remove from library</b>, with a "
     "confirmation. Saves are kept, so adding the game again carries on. Bundled games say they can't be removed."],
    ["<b>Drop a file</b>", "With a mouse, dropping a <font name='Mono'>.couch</font> file on the window opens its "
     "confirmation; dropping a folder opens it in Add games."],
    ["<b>Double-click</b>", "On Windows, double-clicking a <font name='Mono'>.couch</font> file opens Couch Bonbon at "
     "that file's confirmation (or passes it to the launcher already open). Nothing installs until you press Confirm. "
     "For your user only, no admin rights. Settings → <b>Open .couch files with Couch Bonbon</b> turns it off."],
    ["<b>One launcher</b>", "Starting Couch Bonbon while it's already open no longer starts a second copy."],
], [30 * mm, W - 30 * mm]))

s.append(P("What was checked here (Linux, virtual screen)", h))
left = bullets([
    "Automated tests pass, lint and style clean, also for Windows. New: every install status; copy, re-check and "
    "rename; cancel; reinstall really repairs; an update keeps the old version until the new one is ready (and for good "
    "if the new one fails); remove deletes every copy and keeps saves; the folder browser; the lock and hand-over.",
    "Each safety rule was broken on purpose once, and a test failed each time.",
    "End to end: install from Downloads → the card appears and is focused; an update unpacks, then the old version is "
    "deleted; remove → files and unpacked copy gone, Recently played updated.",
    "A second launcher started with a file hands it to the running one, which opens the confirmation (also over an "
    "open dialog). A 600 MB copy shows its progress; cancelling part way or a file cut short leaves nothing behind.",
    "Headless tests drive the screens' logic: a file reaching its confirmation and installing only on Confirm, "
    "removing a played game, the hand-over waiting while Settings is open.",
    "Found this way and fixed: an installed update was never unpacked while the older version was still shown. "
    "Found in review and fixed: removing a damaged file, an old hand-over request opening on the next start, a drop "
    "over Settings.",
    "Windows CI writes and removes the file-type entries under a test key, and checks the hand-over with two "
    "real launcher processes.",
], sbullet)
right = (shot("add-games-downloads.png", 82 * mm, "Add games: a folder with every kind of file.")
         + shot("install-confirm.png", 82 * mm, "The confirmation, also reached by double-click or drop."))
side = Table([[left, right]], colWidths=[W - 86 * mm, 86 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0),
                          ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)

s.append(PageBreak())
s.append(P("Screens", h))
grid = Table([
    [shot("library-add-games-tile.png", 84 * mm, "The Add games tile."),
     shot("add-games-places.png", 84 * mm, "Choosing where to look.")],
    [shot("game-options.png", 84 * mm, "Game options on a card."),
     shot("remove-confirm.png", 84 * mm, "Remove asks first; saves are kept.")],
], colWidths=[W / 2, W / 2])
grid.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0)]))
s.append(grid)

s.append(P("Short test on the laptop", h))
s.append(P("Download <font name='Mono'>couch-bonbon-windows-x64</font> and <font name='Mono'>couch-files</font> from "
           "the latest green CI run on <font name='Mono'>phase-8/install-from-launcher</font>. Unzip Couch Bonbon, and "
           "put the two <font name='Mono'>.couch</font> files in Downloads (they are already in your library if you "
           "copied them by hand before; remove them first with Game options).", small))
checks = [
    ("1 · Add games", "Library → Add games → Downloads. Do both files show a cover and “New”? Install one with the "
     "controller only. Does it appear in the library, focused, and play?"),
    ("2 · USB stick", "Copy a .couch file to a USB stick and plug it in. Does the stick show under Add games? Install from it."),
    ("3 · Double-click", "Start Couch Bonbon once (this registers .couch files), quit it, then double-click the other "
     ".couch file in Explorer. Does Couch Bonbon start at its confirmation? Then, with Couch Bonbon open, double-click "
     "it again: does the open launcher show the confirmation (it may only flash in the taskbar)?"),
    ("4 · Remove", "Game options (Square / Y) → Remove on one of them. Gone from the library? Add it again: are its "
     "saves still there?"),
    ("5 · Setting", "Settings → Open .couch files with Couch Bonbon → Off. Does double-click stop opening it?"),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 24 * mm, W - 30 * mm]))
s.append(P("<b>Send back:</b> pass/fail per line and <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\launcher\\logs\\"
           "couch.log</font>. Still open from Phase 7: the laptop check and GPU % figures.", small))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 8 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 8 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
