from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys

OUT = sys.argv[1]
SHOTS = sys.argv[2:4]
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
s.append(P("Couch Bonbon — Phase 2 Digest", title))
s.append(P("First playable game package  ·  10 December 2026  ·  Branch <font name='Mono'>phase-2/rover-package</font>  ·  "
           "includes the combined Phase 1 + 2 test guide", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 2 is built and verified in the build environment, <b>ready for your approval</b>. "
                   "As agreed (D-016), Phase 1 and Phase 2 are tested together on the Windows 10 TV laptop; fixes from that "
                   "test go into Phase 3. Phase 1 is merged into <font name='Mono'>main</font>. "
                   "<b>One manual step for you:</b> GitHub → Settings → General → Default branch → <font name='Mono'>main</font> "
                   "(the build environment isn't allowed to change repository settings).", body)]], colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Bonbon Rover</b>", "An original low-poly arena game for 1–2 players (D-018): steer a rover by pointing the stick, "
     "boost with the bottom button, collect glowing bonbons in a 90-second round; gold ones are worth 3, and ramming the other "
     "rover knocks a bonbon loose. Procedural models and synthesised sounds only. Title → join → countdown → round → results; "
     "best solo score is saved."],
    ["<b>Game package</b>", "<font name='Mono'>manifest.toml</font> + <font name='Mono'>bin/</font> + <font name='Mono'>assets/</font> + "
     "<font name='Mono'>metadata/</font> (hero and icon made from the game). The runtime finds the package next to the executable and "
     "loads assets only from it; saves go to <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\bonbon_rover</font>. "
     "Manifest reference written up in <font name='Mono'>docs/MANIFEST.md</font>."],
    ["<b>Runtime additions</b>", "Shared “Who's playing?” join screen (D-009) with each card showing its own controller's prompts; "
     "reconnect prompt if a controller drops mid-game; per-player input that ignores the button used to close a menu; "
     "sandboxed save helper; frame-pacing readout; <b>Volume</b> in the comfort menu (D-017); a readable error screen if game "
     "files are missing; <font name='Mono'>--self-check</font> mode."],
    ["<b>Tooling &amp; CI</b>", "<font name='Mono'>cargo xtask package / self-check / smoke</font>. CI on Windows now runs the runtime "
     "tests, builds the package, self-checks it on Windows and uploads <font name='Mono'>bonbon-rover-windows-x64</font>."],
], [30 * mm, W - 30 * mm]))

s.append(P("What was verified here (no TV, controllers or audio device)", h))
left = bullets([
    "80 automated tests pass (simulated DualSense + Switch Pro join, pick sides, ready up, reconnect); lint and style clean.",
    "Packaged game run from a <b>read-only copy</b> in an unrelated folder with all build-tree hints removed: every asset loads "
    "from the package and nothing is written outside the data folder. Deleting one asset is detected (negative control).",
    "Self-check passes on Linux here and on Windows in CI (see CI result in the hand-over message).",
    "Headless renders: title, join screen, two-player round, results, night-dim + blue-light applied over game and HUD.",
    "Found and fixed: a D-pad tap shorter than one frame was lost; the button that closes the pause menu also acted on the screen behind it. Join screen, HUD and results fit at 175% text size.",
], sbullet)
img = Image(SHOTS[0], width=74 * mm, height=74 * mm * 720 / 1280)
cap = P("“Who's playing?” — DualSense ready as Player 1, Switch Pro picking a side (headless render).",
        ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4))
side = Table([[left, [img, Spacer(1, 2), cap]]], colWidths=[W - 78 * mm, 78 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)
s.append(Spacer(1, 2))
s.append(P("<b>Not verified yet:</b> anything on the real laptop — controllers through Windows (and Steam Input), sound, "
           "frame pacing on a real GPU and TV, and how the game feels.", small))

s.append(P("Defaults you can veto", h))
s.extend(bullets([
    "<b>The game itself</b> (D-018) — Bonbon Rover as the Phase 2 prototype.  ·  <b>Volume</b> as a comfort setting (D-017).",
    "Solo play also goes through the join screen (press the bottom button three times: Play, take a side, Ready).",
    "Console window stays visible behind the game until after your first hardware test, so startup errors are visible.",
    "Still open from Phase 1: licence MIT OR Apache-2.0; names; primary-monitor rule.",
], sbullet))

# ---------------- page 2 ----------------
s.append(PageBreak())
s.append(P("How to test on the Windows 10 TV laptop (Phases 1 and 2 together)", h))
s.append(P("On GitHub open <b>Actions → CI</b>, pick the latest green run on <font name='Mono'>phase-2/rover-package</font> and "
           "download both artifacts: <font name='Mono'>bonbon-rover-windows-x64</font> (the game package) and "
           "<font name='Mono'>couch-bonbon-windows-x64</font> (Comfort Lab). Unzip each. Make the TV the main display "
           "(Settings → System → Display → “Make this my main display”).", body))
s.append(P("cd bonbon-rover-windows-x64<br/>.\\bin\\bonbon_rover.exe --self-check    &lt;- optional: pass/fail report, no window<br/>"
           ".\\bin\\bonbon_rover.exe                 &lt;- or double-click it in Explorer", code))
s.append(P("Keep the unzipped folder together — the game reads <font name='Mono'>manifest.toml</font> and "
           "<font name='Mono'>assets\\</font> from it. Run Comfort Lab with <font name='Mono'>comfort_lab.exe</font>.", small))

s.append(P("Bonbon Rover controls", h))
s.append(table([
    ["Action", "DualSense", "Switch Pro", "What it does"],
    ["Join / ready / boost", "Cross", "B (bottom)", "Title: play. Join screen: join, take a side, ready. In game: boost"],
    ["Back", "Circle", "A (right)", "Un-ready → back to the middle → leave. Results: change players"],
    ["Steer", "Left stick", "Left stick", "Tilt towards where you want to go; tilt more to go faster"],
    ["Pick a side", "D-pad / stick left/right", "D-pad / stick", "Move your card to Player 1 or Player 2"],
    ["Pause &amp; settings", "Options", "+", "Pause; all comfort settings incl. Volume; Quit"],
    ["Diagnostics", "Hold Create 1.5 s", "Hold − 1.5 s", "Controller IDs, monitor, refresh, <b>frame times and late frames</b>"],
], [31 * mm, 33 * mm, 25 * mm, W - 89 * mm]))

s.append(P("Test checklist", h))
checks = [
    ("Phase 1", "Run through the Phase 1 checklist in <font name='Mono'>docs/Phase-1-Digest.pdf</font> with Comfort Lab (display, both pads, prompts, filters, 175% text, persistence)."),
    ("Package", "The self-check prints “self-check passed”. The game opens fullscreen on the TV with sound."),
    ("Solo", "One controller: Play, take a side, Ready, drive a round. The stick feels predictable; boost works; the score counts; results show; your best score is kept after restarting."),
    ("Two players", "DualSense + Switch Pro: both join, each card shows that pad's own buttons, pick opposite sides, both ready. Each pad drives its own rover."),
    ("Reconnect", "Mid-round, switch one controller off: the game pauses and asks for it; turning it on (or another pad) and pressing the bottom button continues."),
    ("Menus", "Pause → Resume with the bottom button: the rover does <b>not</b> boost. Change Volume: the next sounds are quieter."),
    ("Comfort", "Night dimming / blue-light affect the game and the HUD. “Reduce camera shake”: bumps no longer shake. “Reduce flashing”: gold bonbons only tint softly."),
    ("Smoothness", "Open diagnostics during a round: refresh rate matches the TV; “late” stays near 0; driving looks smooth (no judder)."),
    ("No keyboard", "Everything above works with controllers alone."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 23 * mm, W - 29 * mm]))

s.append(P("What to send back", h))
s.extend(bullets([
    "Pass/fail per line plus anything that felt off (gameplay feel is welcome feedback too). Photos of the TV help.",
    "Logs: <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\bonbon_rover\\logs\\couch.log</font> (includes frame-pacing summaries) "
    "and, after a crash, <font name='Mono'>panic.log</font> in the same folder; Comfort Lab's log is under "
    "<font name='Mono'>saves\\comfort_lab\\logs</font>. The console window's text if it shows an error.",
    "If prompts are wrong: a photo of the diagnostics overlay. If Steam is running, try once with Steam closed.",
], sbullet))
s.append(Spacer(1, 4))
s.append(P("<b>Next — Phase 3:</b> the TV launcher (library carousel, hero banners, launching Bonbon Rover and returning), plus "
           "fixes from this test. It starts with a plan reviewed by the advisor, as before.", body))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 2 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 2 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
