from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys

OUT = sys.argv[1]
SHOTS = sys.argv[2:4]  # closed-with-controller notice, Firefly Meadow gameplay
CI = sys.argv[4] if len(sys.argv) > 4 else "pending"
SIZE = sys.argv[5] if len(sys.argv) > 5 else "see the CI log"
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
s.append(P("Couch Bonbon — Phase 5 Digest", title))
s.append(P("Close a frozen game from the controller · a 2D example game  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-5/close-and-2d</font>  ·  includes the combined Phases 1–5 test guide", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 5 is built, checked in the build environment and <b>merged into main</b> (approved, D-030). "
                   f"Windows CI: <b>{CI}</b>. This guide replaces the Phase 4 one: test Phases 1–5 together "
                   "on the Windows 10 laptops. Item 1 (the launcher gets the TV and controllers back after a game) is still the "
                   "most important; item 4 is new: <b>closing a frozen game with the controller</b>.", body)]], colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Close a frozen game</b>", "If a game stops drawing, hold <b>Select + Pause</b> (DualSense: Create + Options; Switch: − and +) "
     "for 3 seconds. The game closes and the launcher says “You closed … with the controller”, with <b>Back to library</b> / "
     "<b>Try again</b>. A game that is still running ignores the hold, so nothing is lost by accident. Each game started by "
     "the launcher has a small watcher of its own that keeps working while the game is stuck. Comfort Lab's menu has a "
     "<b>Freeze test</b> item. Off switch: <font name='Mono'>lifeline = false</font> under <font name='Mono'>[input]</font> in "
     "<font name='Mono'>comfort.toml</font>."],
    ["<b>Firefly Meadow</b>", "An original, calm 2D game for 1–4 players together: steer a glowing lantern through a night meadow "
     "and catch drifting fireflies into a shared jar; gusts of wind scatter them. 90-second rounds, nobody loses, nothing "
     "flashes. It shows that a 2D game gets everything the 3D games get: TV fullscreen, text scaling, button prompts, the "
     "pause menu, comfort filters, saves, packaging."],
    ["<b>Release</b>", f"The release zip now has three games. Size: <b>{SIZE}</b>. Launcher contract 0.1.1 (one addition: "
     "exit code 79, “closed by the player”); games and launchers of 0.1.0 and 0.1.1 accept each other."],
], [31 * mm, W - 31 * mm]))

s.append(P("What was checked here (Linux, virtual screen, simulated controllers)", h))
left = bullets([
    "Automated tests pass, lint and style clean, also for Windows. New: the hold timer (3 s, letting go starts over, two pads "
    "don't add up, a running game ignores it), ending a stuck game from the launcher, Firefly Meadow's rules and saves.",
    "Launcher check (also in Windows CI): Comfort Lab frozen on purpose with a simulated hold closes with exit code 79 after "
    "about 4 s and the calm notice text. Every test game has a time limit, so a broken close fails CI instead of hanging it.",
    "End to end: launcher → Comfort Lab with the hold simulated from the start → it kept running normally (ignored) → "
    "Freeze test → closed 2 s later → notice shown, focus back at once.",
    "Firefly Meadow with 1, 2 and 4 simulated controllers (lanterns pushed into the corners stay clear of the HUD at 100% and 175% text); a player "
    "unplugging mid-round and carrying on with another controller; back to the title clears the meadow; night dimming and "
    "blue light filter on the 2D picture; results and best jar saved.",
], sbullet)
img = Image(SHOTS[0], width=78 * mm, height=78 * mm * 1080 / 1920)
img2 = Image(SHOTS[1], width=78 * mm, height=78 * mm * 1080 / 1920)
capst = ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4)
side = Table([[left, [img, Spacer(1, 1), P("After Comfort Lab's Freeze test and the hold.", capst), Spacer(1, 3),
                      img2, Spacer(1, 1), P("Firefly Meadow, four players, lanterns pushed to the edges.", capst)]]], colWidths=[W - 82 * mm, 82 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)
s.append(Spacer(1, 2))
s.append(P("<b>Not checked yet:</b> anything on the real laptops. New in Phase 5: real controllers closing a frozen game on Windows "
           "(the tests here simulate the hold), and whether the launcher receives controller input while a game is in front "
           "(its log now counts it; that decides whether a launcher-side backup is added later).", small))

s.append(P("Defaults you can veto", h))
s.extend(bullets([
    "<b>The hold closes only a game that has stopped drawing</b> (D-028); a running game ignores it.",
    "<b>Firefly Meadow ships in the release zip</b> (D-028).",
    "No launcher-side backup yet: a game frozen so hard that its own watcher stops too still needs Alt+F4 or Task Manager (Ctrl+Shift+Esc), as before.",
], sbullet))

# ---------------- page 2 ----------------
s.append(PageBreak())
s.append(P("How to test on the Windows 10 laptops (Phases 1–5 together)", h))
s.append(P("On GitHub open <b>Actions → CI</b>, pick the latest green run on <font name='Mono'>main</font> (or "
           "<font name='Mono'>phase-5/close-and-2d</font> before the merge) and download "
           "<font name='Mono'>couch-bonbon-windows-x64</font>. Copy it to a USB stick for the clean laptop. Unzip it anywhere and keep "
           "the folder together. Make the TV the main display (Settings → System → Display → “Make this my main display”), then "
           "double-click <b>couch_launcher.exe</b>. If Windows says “Windows protected your PC”, click <b>More info → Run anyway</b>.", body))
s.append(P("cd couch-bonbon-windows-x64<br/>"
           ".\\couch_launcher.exe --self-check   &gt; check.txt    &lt;- optional: games found<br/>"
           ".\\couch_launcher.exe --check-launch &gt; launch.txt   &lt;- optional: starts each game in check mode<br/>"
           ".\\couch_launcher.exe                                &lt;- or double-click it", code))

s.append(P("Test checklist", h))
checks = [
    ("1 · Return", "<b>Most important.</b> Start Bonbon Rover from the launcher, play a little, Quit. The launcher is back on the "
     "TV, in front, and the controller works at once (no mouse click). 3 times, also once with Comfort Lab and Firefly Meadow. "
     "If it fails: note what is on screen, then try Alt+Tab or a click and see if the pad works again."),
    ("2 · Clean laptop", "On the laptop with nothing installed: unzip from USB, start the launcher. It opens, all three games run. "
     "Note any SmartScreen or antivirus message, and any “missing DLL” or GPU message (send a photo)."),
    ("3 · Crash test", "Comfort Lab → menu → <b>Crash test</b>. The launcher comes back with a notice naming the crash; no Windows "
     "error box appears. <b>Try again</b> restarts Comfort Lab; <b>Back to library</b> returns."),
    ("4 · Freeze test", "<b>New.</b> Comfort Lab → menu → <b>Freeze test</b>: the picture stops. <b>Wait 10 seconds</b>, then hold "
     "<b>Create + Options</b> (DualSense) for 3 seconds: the launcher comes back saying “You closed Comfort Lab with the "
     "controller”. Repeat with the Switch Pro (<b>− and +</b>). Then, in a running game, hold the same two buttons for 5 "
     "seconds: nothing should close (the pause menu may open). If the frozen game does not close, note what Windows shows "
     "(“Not Responding”?) and close it with Alt+F4 or, if that does nothing, Task Manager (Ctrl+Shift+Esc)."),
    ("5 · Firefly Meadow", "<b>New.</b> Play a round alone and one with two controllers: lanterns follow the sticks, fireflies are "
     "caught, the jar counts, results show. Turn one controller off mid-round, press <b>Cross</b> on another: that player carries on. "
     "Night dimming and blue light filter change the picture; text fits at 175%."),
    ("6 · .couch game", "From the same CI run download <font name='Mono'>couch-files</font> and unzip it. Delete the folder "
     "<font name='Mono'>games\\comfort_lab</font>, copy the Comfort Lab <font name='Mono'>.couch</font> file into "
     "<font name='Mono'>%APPDATA%\\couch_bonbon\\packages\\</font> and start the launcher: “Getting ready…” briefly, then it "
     "plays. Rename any text file to <font name='Mono'>broken.couch</font> there and restart: it is greyed out with a reason."),
    ("7 · Launcher", "Fills the TV; pictures show; Left/Right, Up/Down work; Recently played updates; Circle/A asks before quitting."),
    ("8 · Settings", "Night dimming changed in the launcher applies in a game, and back. The stick view dot follows the stick."),
    ("9 · Phases 1–2", "Comfort Lab: prompts match the pad, bottom button confirms, filters change the whole picture, 175% text fits. "
     "Bonbon Rover: solo and two-player rounds, pad switched off mid-round pauses, Volume works, smooth play."),
    ("10 · No keyboard", "Everything above works with controllers alone; no console windows flash up."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 26 * mm, W - 32 * mm]))

s.append(P("What to send back", h))
s.extend(bullets([
    "Pass/fail per line plus anything that felt off. Photos of the TV help, especially of any Windows message.",
    "Logs, all under <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\</font>: the launcher's "
    "<font name='Mono'>launcher\\logs\\couch.log</font> (it also says whether controller input reached it while a game ran) "
    "and <font name='Mono'>panic.log</font> if present, each game's last run in <font name='Mono'>launcher\\logs\\games\\</font>, "
    "and the games' own <font name='Mono'>&lt;game&gt;\\logs\\couch.log</font>.",
    "<font name='Mono'>check.txt</font> / <font name='Mono'>launch.txt</font> from both laptops if you ran the optional checks.",
], sbullet))
s.append(Spacer(1, 4))
s.append(P("<b>Next:</b> fixes from this test; then, if Windows passes controller input to the launcher in the background, the "
           "launcher-side close backup. New work starts with a plan reviewed by the advisor, as before.", body))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 5 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 5 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
