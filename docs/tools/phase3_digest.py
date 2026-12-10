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
s.append(P("Couch Bonbon — Phase 3 Digest", title))
s.append(P("The TV launcher  ·  10 December 2026  ·  Branch <font name='Mono'>phase-3/launcher</font>  ·  "
           "includes the combined Phases 1–3 test guide", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 3 is built and checked in the build environment, <b>ready for your approval</b>. "
                   f"Windows CI on the final commit: <b>{CI}</b>. As agreed (D-020), Phases 1, 2 and 3 are now tested together "
                   "on the Windows 10 TV laptop, and fixes follow that test. The one thing that can only be checked on the "
                   "real laptop is <b>whether the launcher gets the TV and the controllers back when a game ends</b>; it is "
                   "item 1 of the checklist.", body)]], colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>Launcher</b>", "A fullscreen library for the TV: the focused game's picture, name, badges (frame rate, players, "
     "controllers) and description on top; game cards below; <b>Recently played</b> in the top-right corner. Controller only. "
     "Games that are broken or need a newer Couch Bonbon are greyed out with the reason."],
    ["<b>Launching games</b>", "Each game runs as its own program, started from its package folder, on the launcher's monitor, "
     "with no console window (D-021). The launcher waits in the background, ignores the controllers and uses almost no power. "
     "When the game ends it comes back to the front and only listens again once every button is released."],
    ["<b>Crashes &amp; failures</b>", "If a game exits with an error or can't start, the launcher shows a notice with the exit code "
     "and where the game's log is. It never leaves a dead screen."],
    ["<b>Settings</b>", "The same comfort menu as the games, plus a <b>System</b> panel (display, versions, folders searched) and a "
     "live stick view that shows the deadzone. Changes made inside a game show up in the launcher when you return, and the "
     "other way round."],
    ["<b>Fixes carried over</b>", "Settings files written by an older version keep keys they don't know (D-017 gap). Games launched "
     "by the launcher hand Windows' “foreground” right back to it when they end. Bonbon Rover reads its player count from its "
     "manifest. Comfort Lab is now a package with art too."],
    ["<b>Tooling &amp; CI</b>", "<font name='Mono'>cargo xtask bundle</font> builds one folder: launcher + both games. "
     "<font name='Mono'>--self-check</font> and <font name='Mono'>--check-launch</font> test it without a TV. Windows CI runs both "
     "on the real bundle and uploads <font name='Mono'>couch-bonbon-windows-x64</font>."],
], [31 * mm, W - 31 * mm]))

s.append(P("What was checked here (Linux, virtual screen, simulated controllers)", h))
left = bullets([
    "99 automated tests pass, including real child processes (exit codes, missing program, a test game that exits "
    "with code 3) and the full launch → wait → return cycle. Lint and style clean, also for Windows.",
    "End to end: Bonbon Rover started from the launcher, ran fullscreen and exited; the launcher lost and regained focus "
    "and Recently played updated. A setting changed inside the game (night dimming 15%) showed up in the launcher.",
    "Crash notice, greyed-out “Needs update” game, settings and System panel, and the whole library at 175% text size.",
    "Found and fixed: at 175% the library ran off the bottom of the screen; Up never reached Recently played.",
], sbullet)
img = Image(SHOTS[0], width=78 * mm, height=78 * mm * 1080 / 1920)
cap = P("The launcher library with Recently played (virtual screen).",
        ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4))
side = Table([[left, [img, Spacer(1, 2), cap]]], colWidths=[W - 82 * mm, 82 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)
s.append(Spacer(1, 2))
s.append(P("<b>Not checked yet:</b> everything on the real laptop — above all, focus and controllers after a game ends on "
           "Windows; also two fullscreen programs on one TV, sound, and frame pacing on a real GPU.", small))

s.append(P("Defaults you can veto", h))
s.extend(bullets([
    "<b>Console windows</b> (D-021, confirmed): none for the release launcher and for games it starts.",
    "<b>Library details</b> (D-022): missing art shows a coloured card with initials; Recently played is a small corner list "
    "(up to 3); at large text sizes the description is hidden and the screen shrinks to fit.",
    "Still open from earlier phases: licence MIT OR Apache-2.0; names; primary-monitor rule.",
], sbullet))

# ---------------- page 2 ----------------
s.append(PageBreak())
s.append(P("How to test on the Windows 10 TV laptop (Phases 1, 2 and 3 together)", h))
s.append(P("On GitHub open <b>Actions → CI</b>, pick the latest green run on <font name='Mono'>phase-3/launcher</font> and download "
           "<font name='Mono'>couch-bonbon-windows-x64</font> — one download now holds the launcher and both games (the separate "
           "Bonbon Rover download is gone). Unzip it anywhere and keep the folder together. Make the TV the main display "
           "(Settings → System → Display → “Make this my main display”). Then double-click <b>couch_launcher.exe</b>.", body))
s.append(P("cd couch-bonbon-windows-x64<br/>"
           ".\\couch_launcher.exe --self-check   &gt; check.txt    &lt;- optional: games found<br/>"
           ".\\couch_launcher.exe --check-launch &gt; launch.txt   &lt;- optional: starts each game in check mode<br/>"
           ".\\couch_launcher.exe                                &lt;- or double-click it", code))
s.append(P("The launcher has no console window, so the two checks only print into the file you name. Both should end with "
           "“passed”. Each game can still be started on its own from <font name='Mono'>games\\&lt;game&gt;\\bin\\</font>.", small))

s.append(P("Launcher controls", h))
s.append(table([
    ["Action", "DualSense", "Switch Pro", "What it does"],
    ["Pick a game", "D-pad / left stick", "D-pad / left stick", "Left/Right along the library; Up to Recently played, Down back"],
    ["Play", "Cross", "B (bottom)", "Starts the focused game; the launcher waits behind it"],
    ["Settings", "Options", "+", "Comfort menu + System panel + stick view; L1/R1 switch columns"],
    ["Quit", "Circle", "A (right)", "Asks “Quit Couch Bonbon?”"],
    ["Back to the launcher", "Options → Quit", "+ → Quit", "Inside a game: its menu's Quit returns to the launcher"],
    ["Diagnostics", "Hold Create 1.5 s", "Hold − 1.5 s", "Controller ids, monitor, refresh, frame times"],
], [33 * mm, 30 * mm, 27 * mm, W - 90 * mm]))

s.append(P("Test checklist", h))
checks = [
    ("1 · Return", "<b>Most important.</b> Start Bonbon Rover from the launcher, play a little, Quit. The launcher is back on the "
     "TV, in front, and the controller works straight away (no mouse click needed). Do this 3 times, also once with Comfort Lab. "
     "If it fails: note what is on screen, then try Alt+Tab or a click and see if the pad works again."),
    ("2 · Launcher", "Fills the TV; both games show their pictures; Left/Right, Up/Down work; Recently played lists the last game; "
     "Circle/A asks before quitting. Quit and restart: the last game is still selected."),
    ("3 · Settings", "In the launcher change Night dimming, start a game: it is dimmed too. Change it back inside the game, quit: "
     "the launcher follows. The stick view dot moves with the left stick."),
    ("4 · Phase 1", "With Comfort Lab (from the launcher): DualSense shapes / Switch Pro letters, bottom button confirms on both; "
     "gamma, brightness, night dimming, blue-light change the whole picture; 175% text fits; settings persist."),
    ("5 · Phase 2", "Bonbon Rover: solo round, best score kept; two players (DualSense + Switch Pro) each drive their own rover; "
     "switching a pad off mid-round pauses and asks for it; Resume does not boost; Volume works; smooth (diagnostics: “late” near 0)."),
    ("6 · TV", "Games open on the same screen as the launcher; no console windows flash up; no second window left behind."),
    ("7 · No keyboard", "Everything above works with controllers alone."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 23 * mm, W - 29 * mm]))

s.append(P("What to send back", h))
s.extend(bullets([
    "Pass/fail per line plus anything that felt off. Photos of the TV help.",
    "Launcher log: <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\launcher\\logs\\couch.log</font>. If item 1 fails, it should "
    "contain “launcher window lost focus” / “gained focus” lines, or “focus did not come back; minimising and restoring”.",
    "Each game's output when started by the launcher: <font name='Mono'>saves\\launcher\\logs\\games\\&lt;game id&gt;-last.log</font>; "
    "the games' own logs: <font name='Mono'>saves\\bonbon_rover\\logs\\couch.log</font> and "
    "<font name='Mono'>saves\\comfort_lab\\logs\\couch.log</font>; after a crash, <font name='Mono'>panic.log</font> in the same folder.",
    "<font name='Mono'>check.txt</font> / <font name='Mono'>launch.txt</font> if you ran the optional checks. If Steam is running, "
    "try item 1 once with Steam closed.",
], sbullet))
s.append(Spacer(1, 4))
s.append(P("<b>Next:</b> fixes from this test, then Phase 4 (packaging games as single files, a clean-machine test, trimming the "
           "download). It starts with a plan reviewed by the advisor, as before.", body))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 3 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 3 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
