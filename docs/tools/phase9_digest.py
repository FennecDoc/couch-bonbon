from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys


OUT = sys.argv[1]
SHOTS = "docs/screenshots/phase-9/"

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


def shot(name, width, caption, ratio=720 / 1280):
    return [Image(SHOTS + name, width=width, height=width * ratio), Spacer(1, 1), P(caption, capst), Spacer(1, 4)]


s = []
s.append(P("Couch Bonbon — Phase 9 Digest", title))
s.append(P("Installing Couch Bonbon itself  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-9/installer</font>  ·  from “Couch Bonbon is still a zip you unpack”", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 9 is built, and the installer passed every check of its install test in "
                   f"Windows CI on the first run, <b>ready for your approval</b>. CI (Linux and Windows): <b>{CI}</b>. "
                   "The installer's pages and the icon on a real desktop can only be seen on the laptop (last section).",
                   body)]],
               colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Icon</b>", "Your pick, the sofa with a sweet. It is on the launcher program, its window and taskbar button, "
     "the Start menu, Installed apps, the installer and <font name='Mono'>.couch</font> files. Below 32 pixels a "
     "simpler drawing keeps it readable."],
    ["<b>Installer</b>", "<font name='Mono'>couch-bonbon-setup-0.1.0-windows-x64.exe</font> (69 MB). Installs for you "
     "only, <b>no admin password</b>, into <font name='Mono'>%LOCALAPPDATA%\\Programs\\Couch Bonbon</font>. Start menu "
     "entry, an optional desktop shortcut (off), Installed apps entry, “Start Couch Bonbon now” at the end. "
     "<font name='Mono'>.couch</font> files open with it straight away (unless turned off in Settings)."],
    ["<b>Update</b>", "Running a newer setup file closes a running Couch Bonbon, replaces the program and bundled games, "
     "and keeps settings, saves and installed games. An older setup file over a newer install says so and stops."],
    ["<b>Uninstall</b>", "From Installed apps. Refused while Couch Bonbon runs. Asks whether to also remove saves, "
     "settings and installed games, with <b>No</b> as the default. Leaves a portable copy's double-click alone."],
    ["<b>Portable zip</b>", "Unchanged, for a USB stick. It shares settings and saves with an installed copy."],
], [30 * mm, W - 30 * mm]))

s.append(P("What was checked", h))
left = bullets([
    "<b>Windows CI installs it for real</b>, on a fresh runner, in eight steps: install (icons, Installed apps entry, "
    "Start menu shortcut and its target, <font name='Mono'>.couch</font> keys); the installed launcher finds and starts "
    "all three games; marker files in every data folder; an update to a test version 99.0.0 <b>while the launcher "
    "runs</b> (it is closed, the markers stay, a dropped game is gone, the Settings switch is respected); a downgrade "
    "refused; the same version installed again (a repair, as every CI build is 0.1.0); uninstall refused while the launcher is open; uninstall keeping data and a portable copy's registration; "
    "uninstall with data removal, deleting exactly the two data folders.",
    "Here: the launcher's two new options (turn double-click on or off for the installer) with tests, including that "
    "uninstalling removes only its own registration; the icon decodes for the window; lint clean, also for Windows; "
    "the icon builds into the program with the Windows resource compiler.",
    "Not checked by a machine: how the pages look, the “close it first” and “remove your data?” questions, the icon "
    "on a real desktop, and SmartScreen. Those are the laptop test.",
], sbullet)
right = (shot("icon-sizes.png", 82 * mm, "Every size in the icon file, at real pixels, on light and dark.",
              ratio=628 / 808))
side = Table([[left, right]], colWidths=[W - 86 * mm, 86 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0),
                          ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)

s.append(P("Different from the plan", h))
s.extend(bullets([
    "CI uses the Inno Setup already on the runner; the pinned version is only the fallback.",
    "<font name='Mono'>README.txt</font> is shared by the zip and the install folder, so it describes both.",
    "Every build is still version 0.1.0, so a newer CI build over an older one counts as a repair (as planned).",
], sbullet))

s.append(PageBreak())
s.append(P("Short test on the laptop", h))
s.append(P("From the latest green CI run on <font name='Mono'>phase-9/installer</font>, download "
           "<font name='Mono'>couch-bonbon-setup-windows-x64</font> and unzip it. Your settings, saves and installed "
           "games from the zip are kept and shared. Click <b>More info → Run anyway</b> if Windows warns.", small))
checks = [
    ("1 · Install", "Double-click the setup file. No admin password asked? The pages: welcome, desktop shortcut "
     "(unticked), progress, finish with “Start Couch Bonbon now”. Does it start, with your games and saves?"),
    ("2 · Icon", "Is the sofa with a sweet on the window's taskbar button, the Start menu entry, Settings → Apps → "
     "Installed apps, and the setup file? Is it readable at the small sizes? <font name='Mono'>.couch</font> files may "
     "need a sign-out before Explorer shows it."),
    ("3 · Start menu", "Quit, then start Couch Bonbon from the Start menu. Does a <font name='Mono'>.couch</font> file "
     "double-click open it?"),
    ("4 · Update", "With Couch Bonbon open, run the setup file again. Does it offer to close Couch Bonbon? Are your "
     "saves and settings still there after?"),
    ("5 · Uninstall", "With Couch Bonbon open, uninstall from Installed apps: does it say to close it first? Close it "
     "and uninstall again: is the question about your data clear, with No as the default? Answer No. "
     "Gone from the Start menu and Installed apps? Install again: are your saves still there?"),
    ("6 · Portable", "Start the zip copy once. Does double-click on a <font name='Mono'>.couch</font> file now open "
     "that copy?"),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 24 * mm, W - 30 * mm]))
s.append(P("<b>Send back:</b> pass/fail per line, and the Phase 7 and 8 laptop checks and GPU % figures that are "
           "still open.", small))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 9 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 9 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
