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
s.append(P("Couch Bonbon — Phase 4 Digest", title))
s.append(P("Packaging, compatibility &amp; a clean-laptop release  ·  December 2026  ·  Branch "
           "<font name='Mono'>phase-4/packaging</font>  ·  includes the combined Phases 1–4 test guide", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 4 is built and checked in the build environment, <b>ready for your approval</b>. "
                   f"Windows CI on the final commit: <b>{CI}</b>. As agreed (D-024), Phases 1–4 are now tested together on the "
                   "Windows 10 laptops. Two things only real hardware can show: <b>whether the launcher gets the TV and the "
                   "controllers back after a game</b> (item 1) and <b>whether the release runs on a laptop with nothing "
                   "installed</b> (item 2).", body)]], colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>.couch game files</b>", "A game is one file (a zip). Drop it in the packages folder: the launcher checks it and unpacks it "
     "in the background (“Getting ready…”), then it plays like any other game. Damaged or unsafe files are greyed out with a "
     "plain reason, never half-installed. Replacing the file updates the game; deleting it removes it."],
    ["<b>cargo couch</b>", "<font name='Mono'>cargo couch pack</font> builds a game and writes its "
     "<font name='Mono'>.couch</font> file; <font name='Mono'>check</font> tests one without running it. See "
     "<font name='Mono'>docs/PACKAGING.md</font>."],
    ["<b>Crash recovery</b>", "When a game crashes, the launcher comes back with the game's own last error (or the exit code in "
     "plain words) and <b>Back to library</b> / <b>Try again</b>. Windows crash dialogs are switched off for launched games. "
     "Comfort Lab's menu has a <b>Crash test</b> item."],
    ["<b>Version checks</b>", "Games made for another Couch Bonbon version show <b>Needs update</b> or <b>Too old</b>. The launcher "
     "checks again just before starting, and a game handed the wrong launch contract refuses with a clear reason."],
    ["<b>Clean-laptop release</b>", "No Visual C++ runtime needed (built in). CI checks every program only uses DLLs that come "
     "with Windows, then runs the release from a folder with a space and an accent, with a bare PATH. A "
     "<font name='Mono'>README.txt</font> covers the SmartScreen warning. If the launcher can't start (e.g. no suitable GPU), "
     f"it should show a Windows message saying where the log is (not yet seen on Windows). Release size: <b>{SIZE}</b>."],
], [31 * mm, W - 31 * mm]))

s.append(P("What was checked here (Linux, virtual screen, simulated controllers)", h))
left = bullets([
    "131 automated tests pass: archive safety (path tricks, reserved Windows names, zip bombs, symlinks, duplicate names), "
    "unpack/update/remove, version matrix, crash messages, DLL import reader. Lint and style clean, also for Windows.",
    "End to end: Crash test in Comfort Lab → notice with the panic message → Try again restarts it; focus back in about 1 s. "
    "A <font name='Mono'>.couch</font> game unpacked and played; a damaged one greyed out.",
    "The release zip unpacked into “Couch Bonbón test” and checked with a minimal environment: games found, launched, "
    "crash and refusal reported correctly, nothing written inside the folder.",
    "Found and fixed: a launcher crash when the library was rebuilt twice in quick succession.",
], sbullet)
img = Image(SHOTS[0], width=78 * mm, height=78 * mm * 1080 / 1920)
cap = P("The crash recovery notice after Comfort Lab's Crash test.",
        ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4))
side = Table([[left, [img, Spacer(1, 2), cap]]], colWidths=[W - 82 * mm, 82 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)
s.append(Spacer(1, 2))
s.append(P("<b>Not checked yet:</b> anything on the real laptops — focus after a game, a clean laptop, SmartScreen and antivirus, "
           "whether a native (non-Rust) crash still shows a Windows dialog, the startup-failure message box, the GPU of the second laptop, sound, frame pacing.", small))

s.append(P("Defaults you can veto", h))
s.extend(bullets([
    "<b>.couch handling</b> (D-025): the launcher unpacks files itself into a private cache folder that can be deleted any time.",
    "<b>Crash test</b> (D-025): a Comfort Lab menu item only.",
    "A game given the wrong launch contract quits at once (exit code 78) instead of showing its own error screen; "
    "the launcher's notice explains it.",
    "Still open: licence MIT OR Apache-2.0; names; primary-monitor rule. Not in this phase: code signing, an installer.",
], sbullet))

# ---------------- page 2 ----------------
s.append(PageBreak())
s.append(P("How to test on the Windows 10 laptops (Phases 1–4 together)", h))
s.append(P("On GitHub open <b>Actions → CI</b>, pick the latest green run on <font name='Mono'>phase-4/packaging</font> and download "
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
     "TV, in front, and the controller works at once (no mouse click). 3 times, also once with Comfort Lab. If it fails: note "
     "what is on screen, then try Alt+Tab or a click and see if the pad works again."),
    ("2 · Clean laptop", "On the laptop with nothing installed: unzip from USB, start the launcher. It opens, both games run. Note "
     "any SmartScreen or antivirus message, and any “missing DLL” or GPU message (send a photo)."),
    ("3 · Crash test", "Comfort Lab → menu → <b>Crash test</b>. The launcher comes back with a notice naming the crash; no Windows "
     "error box appears. <b>Try again</b> restarts Comfort Lab; <b>Back to library</b> returns. The pad works throughout."),
    ("4 · .couch game", "After item 3: from the same CI run download <font name='Mono'>couch-files</font> and unzip it. Delete the folder "
     "<font name='Mono'>games\\comfort_lab</font> from the launcher folder, copy the Comfort Lab <font name='Mono'>.couch</font> "
     "file into <font name='Mono'>%APPDATA%\\couch_bonbon\\packages\\</font> and start the launcher: Comfort Lab shows "
     "“Getting ready…” briefly, then plays from the file. Then rename any text file to <font name='Mono'>broken.couch</font> "
     "in the same folder and restart: it is greyed out with a reason."),
    ("5 · Launcher", "Fills the TV; pictures show; Left/Right, Up/Down work; Recently played updates; Circle/A asks before quitting."),
    ("6 · Settings", "Night dimming changed in the launcher applies in a game, and back. The stick view dot follows the stick."),
    ("7 · Phases 1–2", "Comfort Lab: prompts match the pad, bottom button confirms, filters change the whole picture, 175% text fits. "
     "Bonbon Rover: solo and two-player rounds, pad switched off mid-round pauses, Volume works, smooth play."),
    ("8 · No keyboard", "Everything above works with controllers alone; no console windows flash up."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 25 * mm, W - 31 * mm]))

s.append(P("What to send back", h))
s.extend(bullets([
    "Pass/fail per line plus anything that felt off. Photos of the TV help, especially of any Windows message.",
    "Logs, all under <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\</font>: the launcher's "
    "<font name='Mono'>launcher\\logs\\couch.log</font> (and <font name='Mono'>panic.log</font> if present), each game's last run in "
    "<font name='Mono'>launcher\\logs\\games\\</font>, and the games' own <font name='Mono'>&lt;game&gt;\\logs\\couch.log</font>.",
    "<font name='Mono'>check.txt</font> / <font name='Mono'>launch.txt</font> from both laptops if you ran the optional checks.",
], sbullet))
s.append(Spacer(1, 4))
s.append(P("<b>Next:</b> fixes from this test. After that, the next phase starts with a plan reviewed by the advisor, as before.", body))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 4 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 4 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
