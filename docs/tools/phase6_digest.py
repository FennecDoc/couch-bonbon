from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys

OUT = sys.argv[1]
SHOTS = sys.argv[2:4]  # launcher hint (silent controller), hint at 175% (no controller)
CI = sys.argv[4] if len(sys.argv) > 4 else "pending"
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
s.append(P("Couch Bonbon — Phase 6 Digest", title))
s.append(P("Keyboard backup · controller hint · log lines for controller problems  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-6/keyboard-and-join</font>  ·  from your first test on the laptop", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 6 is built and checked in the build environment, <b>ready for your approval</b>. "
                   f"Windows CI: <b>{CI}</b>. Item C (fairer joining) waits for your join-order check (test item 3).", body)]],
               colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>A · Keyboard backup</b>", "The keyboard now works in the release launcher and in every game: <b>arrows</b> (or WASD) move, "
     "<b>Enter</b> confirms, <b>Esc</b> opens the settings / pause menu, <b>Backspace</b> goes back (on the library it asks "
     "before quitting). It can also join a game as a player. The controller stays the main way to play. Off switch: "
     "<font name='Mono'>keyboard = false</font> under <font name='Mono'>[input]</font> in <font name='Mono'>comfort.toml</font> "
     "(contract 0.1.2; older games and launchers still work together)."],
    ["<b>B · Controller hint</b>", "When no controller is connected, or a connected one has sent nothing for 15 seconds, the "
     "launcher shows a line above the library: a Switch Pro Controller may not work by USB cable on Windows — try "
     "Bluetooth — and the keyboard works too. It goes away as soon as a controller answers."],
    ["<b>D · Log lines</b>", "Game and launcher logs now record each controller connecting (with a count, to spot one that "
     "keeps dropping out), each button and the first stick movement from each controller, input from a controller that isn't a player, "
     "the pause menu opening and closing (with the controller and button that did it), and the game window losing focus. Your next logs should explain the “screen flash”."],
    ["<b>C · Fairer joining</b>", "<b>Not built yet.</b> Likely cause of “only one player”: the game starts as soon as every "
     "player who has joined is ready, so a second controller that hasn't pressed B yet is left out (reproduced here). The "
     "fix (a short “Starting in 3…” while another controller is connected but hasn't joined) waits for your check."],
], [34 * mm, W - 34 * mm]))

s.append(P("What was checked here (Linux, virtual screen)", h))
left = bullets([
    "Automated tests pass, lint and style clean, also for Windows. New: keyboard on/off, a key held when a game ends, a key "
    "tapped within one frame, the hint rules, contract 0.1.0–0.1.2 accepting each other.",
    "<b>Release build with real key presses</b> (sent to the window, as a keyboard would): Esc opened Settings, Enter started a "
    "game, and the hint showed with no controller. This found one bug, fixed: a very quick arrow-key tap was lost.",
    "Hint: shows with no controller (also at 175% text) and with a silent controller; not shown once a controller answers.",
    "Two simulated Pro Controllers in Bonbon Rover: three B presses on the first start the game alone; the second one's "
    "stick changed nothing on screen (the flash didn't happen here); the new log lines appear, including its Start press "
    "opening the pause menu.",
], sbullet)
img = Image(SHOTS[0], width=78 * mm, height=78 * mm * 1080 / 1920)
img2 = Image(SHOTS[1], width=78 * mm, height=78 * mm * 1080 / 1920)
capst = ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4)
side = Table([[left, [img, Spacer(1, 1), P("Connected controller sending nothing.", capst), Spacer(1, 3),
                      img2, Spacer(1, 1), P("No controller, 175% text.", capst)]]], colWidths=[W - 82 * mm, 82 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)

s.append(PageBreak())
s.append(P("Short test on the laptop", h))
s.append(P("Download <font name='Mono'>couch-bonbon-windows-x64</font> from the latest green CI run on "
           "<font name='Mono'>phase-6/keyboard-and-join</font> (or <font name='Mono'>main</font> after the merge). The library "
           "should show <b>three</b> games.", small))
checks = [
    ("1 · Keyboard", "With no controller on: the hint line shows. Arrows pick a game, Enter plays it, Esc opens the pause "
     "menu, Quit returns. Backspace on the library asks before quitting."),
    ("2 · Hint", "Plug a Pro Controller in by USB (Bluetooth off): after 15 s the hint appears. Pair it by Bluetooth: the "
     "hint goes away on the first button."),
    ("3 · Join order", "Bonbon Rover with two Pro Controllers: press B once on <b>each</b>, then B again on each. Does the second "
     "controller show up under “Not playing” after its first B, and do both players get in?"),
    ("4 · The flash", "If the screen flashes again: what does it look like (dimming, a menu, the window blinking)? Note the time. "
     "Is Steam, BetterJoy or DS4Windows running? (They can change what a controller sends.)"),
    ("5 · Phase 5", "Comfort Lab → menu → Freeze test, wait 10 s, hold − and + for 3 s: “You closed Comfort Lab with the controller”."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 24 * mm, W - 30 * mm]))
s.append(P("<b>Send back:</b> pass/fail per line, and the logs under <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\</font>: "
           "<font name='Mono'>launcher\\logs\\couch.log</font> and the games' logs in <font name='Mono'>launcher\\logs\\games\\</font>.", small))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 6 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 6 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
