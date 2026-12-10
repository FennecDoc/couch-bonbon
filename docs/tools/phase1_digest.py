from reportlab.lib.pagesizes import A4
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, Image, KeepTogether, PageBreak
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib import colors
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import sys

OUT = sys.argv[1]
SHOT = sys.argv[2]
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
s.append(P("Couch Bonbon — Phase 1 Digest", title))
s.append(P("Foundation &amp; TV Ergonomics  ·  10 December 2026  ·  Branch <font name='Mono'>phase-1/foundation</font>", sub))
s.append(Spacer(1, 5))

status = Table([[P("<b>Status:</b> Phase 1 approved by the owner, <b>pending hardware testing</b> on the Windows 10 TV laptop. "
                   "Any fixes found in testing will be carried into Phase 2. "
                   "Code is on GitHub at <font name='Mono'>FennecDoc/couch-bonbon</font>, branch "
                   "<font name='Mono'>phase-1/foundation</font> (spec and decisions also on <font name='Mono'>main</font>). "
                   "CI builds the Windows executable on every push.", body)]], colWidths=[W])
status.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor("#fff6e6")),
                            ("BOX", (0, 0), (-1, -1), 0.6, ACCENT),
                            ("LEFTPADDING", (0, 0), (-1, -1), 7), ("RIGHTPADDING", (0, 0), (-1, -1), 7),
                            ("TOPPADDING", (0, 0), (-1, -1), 5), ("BOTTOMPADDING", (0, 0), (-1, -1), 5)]))
s.append(status)

s.append(P("What was built", h))
s.append(table([
    ["Part", "What it does"],
    ["<b>couch_contract</b>", "Bevy-free contract between launcher and games: <font name='Mono'>manifest.toml</font> schema with "
     "path-safety checks, <font name='Mono'>comfort.toml</font> settings (always clamped to safe ranges), Windows/Linux folders, "
     "and the <font name='Mono'>COUCH_LAUNCH</font> launch protocol. Versioned separately so games don't depend on the launcher's Bevy version."],
    ["<b>couch_core</b>", "The runtime every game gets: borderless fullscreen on the TV with V-Sync; UI sized for 1080p and scaled "
     "for any resolution, independent of Windows display scaling; button actions by physical position; controller detection "
     "(DualSense / Switch Pro / generic) with matching button prompts; full-screen comfort filter (gamma, brightness limit, "
     "night dimming, blue-light) applied over menus too; pause &amp; comfort menu; gamepad-driven UI kit; diagnostics overlay and log."],
    ["<b>Comfort Lab</b>", "The Phase 1 demo app: a 3D scene with glowing objects, live button prompts, camera-shake and "
     "screen-flash effects that respect the accessibility settings."],
    ["<b>Project docs</b>", "<font name='Mono'>docs/SPEC.md</font> (spec with corrections), <font name='Mono'>docs/DECISIONS.md</font> "
     "(D-001–D-014), Phase 1 plan with results, screenshots, README, CI workflow (Linux checks + Windows .exe)."],
], [28 * mm, W - 28 * mm]))

s.append(P("What was verified in the build environment (no TV or controllers available)", h))
left = bullets([
    "37 automated tests pass; code style and lint checks clean.",
    "Whole workspace compiles for Windows (compile check only).",
    "Simulated DualSense and Switch Pro: prompts follow the last pad used; bottom/right buttons are Confirm/Back on both; "
    "D-pad repeat, stick deadzone and unplugging all behave.",
    "Comfort filter checked by pixel comparison on all three frame-buffer types, including that it changes the menu.",
    "4K: identical layout at Windows 100% and 150% scaling; menu fits at 175% text size.",
    "Menu driven by keyboard: navigate, change a setting, saved to <font name='Mono'>comfort.toml</font>.",
], sbullet)
img = Image(SHOT, width=72 * mm, height=72 * mm * 720 / 1280)
cap = P("Pause &amp; comfort menu with PlayStation prompts (headless render).", ParagraphStyle("cap", parent=small, textColor=MUTED, fontSize=7.4))
side = Table([[left, [img, Spacer(1, 2), cap]]], colWidths=[W - 76 * mm, 76 * mm])
side.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("LEFTPADDING", (0, 0), (-1, -1), 0), ("RIGHTPADDING", (0, 0), (0, 0), 6)]))
s.append(side)
s.append(Spacer(1, 2))
s.append(P("<b>Not verified yet:</b> any run on Windows, real controllers (Windows' controller handling or Steam Input may "
           "report them differently), picture quality and frame pacing on the TV, and the CI workflow.", small))

s.append(P("Defaults in use (confirm or change at any time)", h))
s.extend(bullets([
    "Licence MIT OR Apache-2.0 (no LICENSE file added until confirmed)  ·  names: Couch Bonbon, <font name='Mono'>couch_bonbon</font> folder, "
    "<font name='Mono'>org.couchbonbon.*</font> IDs  ·  game opens on the primary display unless a monitor is named in <font name='Mono'>comfort.toml</font>.",
    "Phase 2 two-player join screen: each pad presses Confirm, moves its icon to Player 1 or 2, confirms to start  ·  "
    "L1/R1 switch menu columns  ·  no gamepad force-quit: close a frozen game with keyboard/mouse.",
], sbullet))

# ---------------- page 2 ----------------
s.append(PageBreak())
s.append(P("How to test on the Windows 10 TV laptop", h))
s.append(P("<b>Quickest — download the build:</b> on GitHub open <b>Actions → CI</b>, pick the latest green run on "
           "<font name='Mono'>phase-1/foundation</font>, download the artifact <font name='Mono'>couch-bonbon-windows-x64</font>, "
           "unzip it and double-click <font name='Mono'>comfort_lab.exe</font>. Fonts and shaders are built in; nothing else is needed.", body))
s.append(Spacer(1, 3))
s.append(P("<b>Or build from source:</b> install Rust from rustup.rs (accept the defaults; it adds the Visual Studio C++ build "
           "tools if needed), then run in PowerShell. The first build takes 10–20 minutes.", body))
s.append(P("git clone -b phase-1/foundation https://github.com/FennecDoc/couch-bonbon<br/>"
           "cd couch-bonbon<br/>"
           "cargo run --release -p comfort_lab", code))
s.append(P("Make the TV the main display first "
           "(Settings → System → Display → “Make this my main display”), or add <font name='Mono'>--windowed</font> after "
           "<font name='Mono'>comfort_lab</font> to run in a desktop window.", body))

s.append(P("Controls", h))
s.append(table([
    ["Action", "DualSense", "Switch Pro", "What it does in Comfort Lab"],
    ["Pause", "Options", "+", "Open / close the comfort &amp; settings menu"],
    ["Confirm (bottom)", "Cross", "B", "Select / change a setting; outside the menu: camera shake"],
    ["Back (right)", "Circle", "A", "Close the menu"],
    ["Alt (left)", "Square", "Y", "Screen flash (softened when “Reduce flashing” is on)"],
    ["Move", "D-pad / left stick", "D-pad / left stick", "Move focus; Left/Right change the focused setting"],
    ["Switch column", "L1 / R1", "L / R", "Jump between the two menu columns"],
    ["Diagnostics", "Hold Create 1.5 s", "Hold − 1.5 s", "Controller IDs, detected type, last button, monitor, refresh rate"],
], [30 * mm, 30 * mm, 30 * mm, W - 90 * mm]))

s.append(P("Test checklist", h))
checks = [
    ("Display", "It fills the TV at native resolution, with no tearing or stutter while the cubes spin. Text is comfortable to read from the couch at 100%."),
    ("DualSense", "Plug in (USB or Bluetooth). Prompts change to shapes (cross, circle, square, triangle). Cross confirms, Circle goes back."),
    ("Switch Pro", "Press a button on it: prompts change to letters. The <b>bottom</b> button (B) confirms, the right button (A) goes back. Note if this feels swapped."),
    ("Switching", "Alternate between the two pads: prompts follow whichever was pressed last."),
    ("Comfort filters", "In the menu, change Gamma, Brightness limit, Night dimming and Blue-light filter: the whole picture changes, <b>including the menu itself</b>."),
    ("Text size", "Set “Text &amp; UI size” to 175%: everything grows and the menu stays on screen."),
    ("Accessibility", "Turn on “Reduce camera shake” and “Reduce flashing”: Confirm no longer shakes, Alt only tints softly. Lower “Glow limit”: glow around the spheres fades."),
    ("Persistence", "Quit from the menu (“Quit Game”), start again: your settings are kept."),
    ("No keyboard", "Everything above works with the controller alone."),
]
rows = [["", "Area", "Check"]] + [["☐", f"<b>{a}</b>", b] for a, b in checks]
s.append(table(rows, [6 * mm, 25 * mm, W - 31 * mm]))

s.append(P("What to send back", h))
s.extend(bullets([
    "A pass/fail for each checklist line, plus anything that looked or felt wrong (photos of the TV help).",
    "If the prompts are wrong for a controller: a photo of the diagnostics overlay (hold Create / −) — it shows the controller's "
    "name, USB IDs and detected type. Meanwhile you can set “Button prompts” manually in the menu.",
    "The session log: <font name='Mono'>%APPDATA%\\couch_bonbon\\saves\\comfort_lab\\logs\\couch.log</font> (it also lists every monitor's "
    "name; to force one, add <font name='Mono'>monitor = \"&lt;name&gt;\"</font> under <font name='Mono'>[display]</font> in "
    "<font name='Mono'>%APPDATA%\\couch_bonbon\\config\\comfort.toml</font>).",
    "If Steam is running, also try once with Steam closed — Steam Input can make every pad look like an Xbox controller.",
], sbullet))
s.append(Spacer(1, 4))
s.append(P("<b>Next:</b> fixes from your test results are folded into Phase 2 (first playable 3D game package, sandboxed saves, "
           "two-player join screen). Phase 2 starts with a plan reviewed by the advisor, as before.", body))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("Sans", 7.5)
    canvas.setFillColor(MUTED)
    canvas.drawString(16 * mm, 10 * mm, "Couch Bonbon — Phase 1 Digest")
    canvas.drawRightString(A4[0] - 16 * mm, 10 * mm, f"Page {doc.page}")
    canvas.restoreState()


doc = SimpleDocTemplate(OUT, pagesize=A4, leftMargin=16 * mm, rightMargin=16 * mm, topMargin=14 * mm, bottomMargin=16 * mm,
                        title="Couch Bonbon - Phase 1 Digest", author="Couch Bonbon project")
doc.build(s, onFirstPage=footer, onLaterPages=footer)
