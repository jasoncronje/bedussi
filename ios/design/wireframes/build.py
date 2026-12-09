"""Writes the wireframe boards as HTML. Run: python3 build.py"""

CSS = """
*{box-sizing:border-box;margin:0}
body{background:#f4f4f2;color:#1a1a1a;font:12px/1.35 -apple-system,Helvetica,Arial,sans-serif;padding:28px}
h1{font-size:18px;font-weight:700;margin-bottom:4px}
.sub{color:#555;font-size:13px;margin-bottom:22px}
.board{display:flex;gap:24px;align-items:flex-start}
.col{width:264px}
.ph{width:264px;height:572px;border:1.5px solid #1a1a1a;border-radius:26px;background:#fff;padding:26px 14px 14px;display:flex;flex-direction:column;gap:9px;position:relative}
.n{position:absolute;top:-11px;left:16px;background:#1a1a1a;color:#fff;font-weight:700;font-size:12px;border-radius:10px;padding:1px 9px}
.t{font-size:15px;font-weight:700}
.s{color:#666;font-size:11px}
.b{border:1px solid #1a1a1a;border-radius:8px;padding:8px}
.d{border:1px dashed #888;border-radius:8px;padding:8px}
.g{background:#e9e9e6;border-radius:8px;padding:8px}
.r{display:flex;justify-content:space-between;align-items:center;gap:6px}
.big{font-size:22px;font-weight:700;line-height:1.1}
.huge{font-size:44px;font-weight:700;line-height:1.1;text-align:center}
.k{display:inline-block;border:1px solid #1a1a1a;border-radius:14px;padding:3px 10px;font-weight:600;background:#fff}
.k.f{background:#1a1a1a;color:#fff}
.k.l{padding:9px 22px;font-size:18px;border-radius:22px}
.sw{display:inline-block;width:26px;height:14px;border:1px solid #1a1a1a;border-radius:7px;position:relative;vertical-align:middle}
.sw::after{content:"";position:absolute;top:1px;right:1px;width:10px;height:10px;border-radius:5px;background:#1a1a1a}
.sw.o::after{right:auto;left:1px;background:#aaa}
.tabs{margin-top:auto;border-top:1px solid #1a1a1a;padding-top:8px;display:flex;justify-content:space-around;font-weight:600;color:#888}
.tabs b{color:#1a1a1a;text-decoration:underline;text-underline-offset:3px}
.li{display:flex;justify-content:space-between;align-items:center;padding:7px 0;border-top:1px solid #ccc}
.li:first-child{border-top:0}
.chart{height:70px;background:repeating-linear-gradient(90deg,#d8d8d4 0 10px,#fff 10px 16px);border-radius:6px}
.note{margin-top:12px;font-size:12.5px;color:#333}
.note b{display:block;font-size:13px;margin-bottom:2px}
.note i{display:block;color:#666;font-style:normal;margin-top:4px}
.step{display:grid;grid-template-columns:44px 1fr;gap:8px;padding:7px 0;border-top:1px solid #ccc}
.step:first-child{border-top:0}
.step b{font-size:13px}
.mid{text-align:center}
.two{display:grid;grid-template-columns:1fr 1fr;gap:8px}
.dim{opacity:.35}
.menu{position:absolute;top:52px;left:12px;right:40px;background:#fff;border:1.5px solid #1a1a1a;border-radius:12px;padding:4px 10px;box-shadow:0 6px 0 rgba(0,0,0,.08)}
"""

def tabs(active):
    names = ["Tonight", "Routine", "Sleep", "Settings"]
    return '<div class="tabs">' + "".join(f"<b>{n}</b>" if n == active else f"<span>{n}</span>" for n in names) + "</div>"

# The profile picker sits at the top of every tab.
WHO = '<span class="k">Alex ▾</span>'

def head(title, right=""):
    return f'<div class="r">{WHO}<span class="t">{title}</span><span style="min-width:52px;text-align:right">{right}</span></div>'

def page(title, sub, frames):
    cols = "".join(
        f'<div class="col"><div class="ph"><span class="n">{n}</span>{body}</div><p class="note"><b>{name}</b>{note}</p></div>'
        for n, name, body, note in frames
    )
    return f'<!doctype html><html><head><meta charset="utf-8"><title>{title}</title><style>{CSS}</style></head><body><h1>{title}</h1><p class="sub">{sub}</p><div class="board">{cols}</div></body></html>'

TONIGHT = f"""{head("", '<span class="sw"></span>')}
<div class="mid s" style="margin-top:8px">Left side · cooling · bed is 26.0°</div>
<div class="huge">24.5°</div>
<div class="r" style="justify-content:center;gap:28px"><span class="k l">−</span><span class="k l">+</span></div>
<div class="b r" style="margin-top:10px"><div><div class="s">WAKE</div><div class="big">06:30</div></div><span class="s">Weekdays · in 7 h 49 min ›</span></div>
<div class="s" style="margin-top:4px">RUNNING NOW (from your routine)</div>
<div class="g"><div class="li"><span>Base · Sleep</span><span class="k">Change</span></div><div class="li"><span>Sound · Rain · 19 min</span><span class="k">Stop</span></div></div>
<div class="d s">Next: 23:30 cool to 23.0°</div>"""

you = [
(1, "Tonight (home)", TONIGHT + tabs("Tonight"),
 "The app is locked to one profile: yours. One temperature, one wake time, what your routine is running now."
 "<i>Nothing of your partner's is on this screen.</i>"),
(2, "Profile picker", f"""<div class="dim" style="display:flex;flex-direction:column;gap:9px">{TONIGHT}</div>
<div class="menu"><div class="li"><span><b>Alex</b> · Left side</span><span>24.5° ✓</span></div>
<div class="li"><span><b>Partner</b> · Right side</span><span>Off</span></div>
<div class="li"><span>+ Add profile</span><span></span></div>
<div class="li"><span>Edit profiles</span><span>›</span></div></div>{tabs("Tonight")}""",
 "Tap your name, top left on every tab. Pick another profile and the whole app (Tonight, Routine, Sleep) switches to it."
 "<i>It stays there until you switch back. Each phone remembers its own choice. The list shows each side's state at a glance.</i>"),
(3, "Add or edit a profile", """<div class="r"><span class="k">Cancel</span><b>Profile</b><span class="k f">Done</span></div>
<div class="g"><div class="li"><span>Name</span><b>Alex</b></div></div>
<div class="s">THIS PROFILE SLEEPS ON</div>
<div class="r"><span class="k f">Left side</span><span class="k">Right side</span><span class="k">Both sides</span></div>
<div class="d s">Both sides: the whole bed follows this profile. A profile on a side you take over is paused, not deleted, and comes back when you give the side up.</div>
<div class="g"><div class="li"><span>Copy routine from</span><span>Partner ›</span></div></div>
<div class="d mid" style="margin-top:auto">Delete profile</div>""",
 "A profile is a name plus where it sleeps: left, right or both. This replaces a separate bed-mode setting."
 "<i>Open question: when you pick Both sides (partner away), should the other profile pause by itself, as drawn?</i>"),
]

night = [
(4, "Alarm", """<div class="r"><span class="k">Cancel</span><b>Wake at</b><span class="k f">Done</span></div>
<div class="huge" style="margin:10px 0 0">06:30</div><div class="mid s">in 7 h 49 min</div>
<div class="r" style="justify-content:center;gap:14px"><span class="k">− 5 min</span><span class="k">+ 5 min</span></div>
<div class="r" style="margin-top:6px">""" + "".join(f'<span class="k{" f" if i < 5 else ""}" style="padding:3px 7px">{d}</span>' for i, d in enumerate("MTWTFSS")) + """</div>
<div class="g"><div class="li"><span>Warm the bed first</span><span>20 min <span class="sw"></span></span></div><div class="li"><span>Vibration</span><span>Rising <span class="sw"></span></span></div><div class="li"><span>Sound</span><span>Chimes <span class="sw"></span></span></div></div>
<div class="d s">Changing it here changes the Wake step in your routine.</div>""",
 "Opens when you tap the wake time on Tonight. Everything an alarm does is on this one sheet."
 "<i>Open question: one alarm per routine, or several?</i>"),
(5, "Alarm ringing", """<div style="margin-top:90px" class="mid s">Alex · alarm</div><div class="huge">06:30</div>
<div class="mid s">Bed is at 29.0°</div>
<div style="margin-top:auto;display:flex;flex-direction:column;gap:10px"><div class="b mid" style="padding:16px;font-weight:700;font-size:15px">Snooze 9 min</div><div class="b mid" style="padding:16px;font-weight:700;font-size:15px;background:#1a1a1a;color:#fff">Stop</div></div>""",
 "Takes over the app. Rings on the phone whose profile it is, whichever profile the app is showing."
 "<i>Your partner's alarm never takes over your phone.</i>"),
(6, "Change now (override)", """<div class="r"><b>Base</b><span class="k">Done</span></div>
<div class="r">""" + "".join(f'<span class="k{" f" if p == "Sleep" else ""}">{p}</span>' for p in ["Flat", "Sleep", "Read", "Relax"]) + """</div>
<div class="g"><div class="li"><span>Head</span><span>8° ─●────</span></div><div class="li"><span>Feet</span><span>4° ●─────</span></div></div>
<div class="s">Holds until your routine's next Base step.</div>
<div class="r" style="margin-top:10px"><b>Sound</b><span class="s">Volume ──●──</span></div>
<div class="g"><div class="li"><span>Rain</span><span>Playing · 19 min</span></div><div class="li"><span>White noise</span><span></span></div><div class="li"><span>Ocean</span><span></span></div><div class="li"><span>Off</span><span></span></div></div>
<div class="d s">Base and speaker are shared by the whole bed, so this affects both sleepers.</div>""",
 "The manual remote for Base and sound, one tap from Tonight for the odd night. It never edits the routine."
 "<i>Open question: the Base and speaker are one per bed. If both routines set them, whose wins?</i>"),
]

routine = [
(7, "Routine", f"""{head("Routine")}
<div class="r"><span><span class="k f">Weeknights</span> <span class="k">Weekends</span></span><span class="s">Mon–Fri ›</span></div>
<div class="b" style="padding:2px 8px">
<div class="step"><b>22:00</b><div><b>Bedtime</b><div class="s">27.0° · Base Sleep · Rain 30 min</div></div></div>
<div class="step"><b>23:30</b><div><b>Change</b><div class="s">23.0°</div></div></div>
<div class="step"><b>05:30</b><div><b>Change</b><div class="s">29.0°</div></div></div>
<div class="step"><b>06:30</b><div><b>Wake</b><div class="s">Alarm · vibration · Chimes · Base Flat</div></div></div>
</div><div class="d mid">+ Add a step</div>
<div class="s">Your side turns off 30 min after Wake.</div>{tabs("Routine")}""",
 "Your night as timed steps, top to bottom. Two sets of nights (Weeknights, Weekends) instead of seven separate days."
 "<i>Open question: are two sets enough, or do you need per-day?</i>"),
(8, "Step", """<div class="r"><span class="k">Cancel</span><b>Bedtime</b><span class="k f">Done</span></div>
<div class="g"><div class="li"><span>Time</span><b>22:00</b></div></div>
<div class="s">AT THIS TIME</div>
<div class="g"><div class="li"><span>Temperature</span><span>27.0° <span class="sw"></span></span></div>
<div class="li"><span>Base</span><span>Sleep <span class="sw"></span></span></div>
<div class="li"><span>Sound</span><span>Rain · 30 min <span class="sw"></span></span></div></div>
<div class="d s">Any step can change any of the three. Switched-off lines are left as they are.</div>
<div class="d mid" style="margin-top:auto">Delete step</div>""",
 "One screen edits any step: a time plus what changes. Base and sound are set here once, then start by themselves."),
(9, "Sleep", f"""{head("Sleep")}
<div class="s">LAST NIGHT · uncalibrated</div>
<div class="two"><div class="b"><div class="big">7 h 42</div><div class="s">In bed 22:51 – 06:33</div></div><div class="b"><div class="big">56 bpm</div><div class="s">Heart rate</div></div>
<div class="b"><div class="big">13.8</div><div class="s">Breaths / min</div></div><div class="b"><div class="big">48 ms</div><div class="s">HRV · experimental</div></div></div>
<div class="chart"></div>
<div class="g"><div class="li"><span>Sun 7 Dec</span><span>7 h 10 ›</span></div><div class="li"><span>Sat 6 Dec</span><span>8 h 02 ›</span></div><div class="li"><span>Fri 5 Dec</span><span>6 h 48 ›</span></div></div>{tabs("Sleep")}""",
 "Your nights only. Last night first, then a list; tap one for its charts. Read-only."),
]

rest = [
(10, "Settings", f"""{head("Settings")}
<div class="s">THIS PHONE</div>
<div class="g"><div class="li"><span>Temperature</span><span>°C ›</span></div><div class="li"><span>Alarms ring here for</span><b>Alex ›</b></div></div>
<div class="s">THE BED</div>
<div class="g"><div class="li"><span>Profiles</span><span>2 ›</span></div><div class="li"><span>Hub</span><span>Connected · v0.1 ›</span></div><div class="li"><span>Pair another phone</span><span>QR ›</span></div><div class="li"><span>Update</span><span>Up to date</span></div><div class="li"><span>Prime the water</span><span>›</span></div><div class="li"><span>Export data</span><span>›</span></div></div>{tabs("Settings")}""",
 "Split in two: what belongs to this phone, and what belongs to the bed and is shared by every phone."),
(11, "First run", """<div class="b"><b>1 · Find the hub</b><div class="s">Looks on the home network. Shows it when found.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>2 · Pair</b><div class="s">Scan the QR from the Mac installer or another paired phone.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>3 · Your profile</b><div class="s">Pick an existing one or add yours: name, then Left, Right or Both sides.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>4 · Your nights</b><div class="s">Bedtime and wake time for Weeknights. Makes a starter routine.</div></div>
<div class="d s" style="margin-top:auto">Then straight to Tonight, locked to the profile from step 3.</div>""",
 "Four steps, once per phone. Step 3 is what locks the app to you."),
]

boards = [
    ("1-your-profile", "1 · Your profile", "The app shows one profile at a time. Yours, unless you switch.", you),
    ("2-every-night", "2 · Every night", "Move the alarm, stop it in the morning, override Base or sound for the odd night.", night),
    ("3-routine-and-sleep", "3 · Routine and sleep", "The night you set once, and how it went.", routine),
    ("4-setup", "4 · Setup", "Settings and first run.", rest),
]
for file, title, sub, frames in boards:
    with open(f"{file}.html", "w") as out:
        out.write(page(title, sub, frames))
