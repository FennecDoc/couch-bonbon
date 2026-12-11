from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys

import json

OUT = sys.argv[1]
SHOTS = sys.argv[2:4]  # Rover tiers montage, game settings with the Graphics row
MEAS = json.load(open(sys.argv[4]))  # measurements on the virtual screen (see the plan)
CI = sys.argv[5] if len(sys.argv) > 5 else "pending"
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
s = []
s.append(P("Couch Bonbon — Phase 7 Digest", title))
s.append(P("Cooler running · automatic graphics quality  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-7/graphics-tiers</font>  ·  from “the laptop runs hot”", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 7 is built and checked in the build environment, <b>ready for your approval</b>. "
                   f"Windows CI: <b>{CI}</b>. The detection rule is provisional until your laptop log arrives; fairer joining "
                   "and lower-resolution rendering wait for you (see the last section).", body)]],
               colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Frame cap</b>", "Every game and the launcher draw at most about 60 frames a second (always an even share of the "
     "screen's refresh: 60 Hz → 60, 144 Hz → 72). Also in “Low latency” V-Sync, which used to have no limit at all. "
     "Settings → <b>Frame cap</b>: Auto, 30, 60, 120, Off."],
    ["<b>Calm launcher</b>", "When nothing moves for 2 seconds, the launcher draws about 30 times a second instead of "
     "continuously; any button brings it back at once. It uses the power-saving graphics chip and skips edge smoothing "
     "on its flat menus."],
    ["<b>Graphics tiers</b>", "Settings → <b>Graphics</b>: Auto, Low, Medium, High. Medium and Low are much lighter than "
     "before (fewer shadow passes, no edge smoothing; Low also drops shadows and glow). High is only a little lighter "
     "(about 8% here), so a graphics-card laptop on Auto runs about as before. Your choice always wins."],
    ["<b>Detection</b>", "Each game looks at the graphics chip it runs on and the screen: graphics card → High; built-in "
     "chip → Medium up to 1920×1200, Low above. It re-detects after a new TV or docking, and says once: “Graphics set "
     "to Medium for this computer — change it in Settings”."],
    ["<b>Step-down</b>", "On Auto, a game that keeps missing frames lowers quality one step, says so once, and "
     "remembers it for this computer (judged on at least 30 frames, so slow games count too). Choosing Auto again in Settings detects again."],
], [30 * mm, W - 30 * mm]))

s.append(P("What was checked here (Linux, virtual screen)", h))
s.append(P("Drawing here is done by the processor (no graphics chip), so processor time stands in for drawing work. "
           "Real temperature and graphics load can only be seen on the laptop.", small))
s.append(table([["", "Phase 6", "Phase 7"]] + MEAS["rows"], [62 * mm, (W - 62 * mm) / 2, (W - 62 * mm) / 2]))
s.append(Spacer(1, 4))
left = bullets([
    f"Automated tests pass ({MEAS['tests']}), lint and style clean, also for Windows. New: the frame cap's rhythm, the tier "
    "rules, tiers reaching cameras and lights, the step-down threshold, settings rows, old and new versions working "
    "together, a slow game stepping down only where allowed, the calm launcher waking.",
    "A quick stick flick or D-pad tap while the launcher is calm still moves the selection (a test fails without the fix); letting go of a held stick is not an extra step.",
    "End to end: first run says “Graphics set to High”; with every frame forced late it lowered to Medium after 15 s, "
    "and the next start remembered Medium without a new message.",
    "The launcher's Settings shows what the last game detected.",
], sbullet)
img = Image(SHOTS[0], width=82 * mm, height=82 * mm * 736 / 1296)
img2 = Image(SHOTS[1], width=82 * mm, height=82 * mm * 720 / 1280)
capst = ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4)
side = Table([[left, [img, Spacer(1, 1), P("Bonbon Rover: Low, Medium (top), High, Auto (bottom).", capst), Spacer(1, 3),
                      img2, Spacer(1, 1), P("Game settings with the new Graphics and Frame cap rows.", capst)]]],
             colWidths=[W - 86 * mm, 86 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)

s.append(PageBreak())
s.append(P("Short test on the laptop", h))
s.append(P("Download <font name='Mono'>couch-bonbon-windows-x64</font> from the latest green CI run on "
           "<font name='Mono'>phase-7/graphics-tiers</font> (or <font name='Mono'>main</font> after the merge). Settings "
           "are in <font name='Mono'>%APPDATA%\\couch_bonbon\\config\\comfort.toml</font>.", small))
checks = [
    ("1 · Before", "If you still have the Phase 6 build: Task Manager → Details, add the <b>GPU</b> column. Note GPU % for "
     "the launcher alone (2 minutes on the library), then with Bonbon Rover running. Also note <font name='Mono'>present_mode</font> "
     "in comfort.toml."),
    ("2 · After", "Same with this build. Does the laptop stay cooler? Is the launcher's GPU % near zero after a few seconds idle?"),
    ("3 · Detection", "Start Bonbon Rover: which line appears at the top (“Graphics set to … for this computer”)? Settings → "
     "Graphics should show the same with your graphics chip's name."),
    ("4 · Feel", "Does the launcher react at once to the first button after sitting idle? Is movement in the games smooth?"),
    ("5 · Join order", "From Phase 6: Bonbon Rover with two Pro Controllers, press B once on <b>each</b>, then B again on "
     "each. Do both players get in?"),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 24 * mm, W - 30 * mm]))
s.append(P("<b>Send back:</b> pass/fail per line, GPU % before and after, and the logs under "
           "<font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\</font>: <font name='Mono'>launcher\\logs\\couch.log</font> and "
           "<font name='Mono'>launcher\\logs\\games\\org.couchbonbon.bonbon_rover-last.log</font> (it names your graphics "
           "chip, which calibrates detection).", small))

s.append(P("Waiting for you", h))
s.append(table([
    ["Item", "Needs"],
    ["Detection rule", "Your Rover log: how Windows reports the graphics chip (built-in or graphics card) and the screen size."],
    ["Lower-resolution rendering", "Only if the log shows a 4K screen on a built-in chip: then even Low may run warm, and "
     "drawing below full resolution would be the next step (asked before it's built)."],
    ["Fairer joining", "Your join-order check (test 5)."],
], [42 * mm, W - 42 * mm]))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 7 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 7 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
