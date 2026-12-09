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
.k{display:inline-block;white-space:nowrap;border:1px solid #1a1a1a;border-radius:14px;padding:3px 10px;font-weight:600;background:#fff}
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
    names = ["Bed", "Sleep"]
    return '<div class="tabs">' + "".join(f"<b>{n}</b>" if n == active else f"<span>{n}</span>" for n in names) + "</div>"

# The profile picker sits top left on both tabs, like "Alexs Pod ▾ / Alex" in the Eight Sleep app.
WHO = '<span class="k">Alex ▾</span>'
GEAR = '<span class="k">⚙</span>'

def head(right=GEAR):
    return f'<div class="r">{WHO}<span class="s">Left side</span>{right}</div>'

def back(title, right=""):
    return f'<div class="r"><span class="k">‹</span><b>{title}</b><span style="min-width:30px;text-align:right">{right}</span></div>'

def card(title, body, sub=""):
    return f'<div class="b"><div class="r"><b>{title}</b><span class="s">{sub} ›</span></div>{body}</div>'

def chips(items, on):
    return '<div class="r" style="margin-top:6px">' + "".join(f'<span class="k{" f" if i == on else ""}">{i}</span>' for i in items) + "</div>"

def page(title, sub, frames):
    cols = "".join(
        f'<div class="col"><div class="ph"><span class="n">{n}</span>{body}</div><p class="note"><b>{name}</b>{note}</p></div>'
        for n, name, body, note in frames
    )
    return f'<!doctype html><html><head><meta charset="utf-8"><title>{title}</title><style>{CSS}</style></head><body><h1>{title}</h1><p class="sub">{sub}</p><div class="board">{cols}</div></body></html>'

PHASES = """<div class="r" style="margin-top:6px;text-align:center"><div><div class="s">BEDTIME</div><b>0</b></div><div><div class="s">NIGHT</div><b>−5</b></div><div><div class="s">DAWN</div><b>0</b></div></div>"""

TEMP_CARD = card("Temperature", PHASES + """<div class="r" style="justify-content:center;gap:18px;margin-top:8px"><span class="k l">−</span><div class="mid"><div class="big">−5</div><div class="s">Night · on</div></div><span class="k l">+</span></div>
<div class="mid s" style="margin-top:4px">Tap the number to turn your side off</div>""")

ALARM_CARD = card("Alarm", """<div class="r" style="margin-top:6px"><div><div class="big">06:30</div><div class="s">Weekdays · in 7 h 49 min</div></div><span class="sw"></span></div>
<div class="r" style="margin-top:6px;justify-content:flex-start"><span class="k">Warm 06:00</span><span class="k">+4</span><span class="k">Vibrate</span></div>""")

BED_TOP = head() + TEMP_CARD + ALARM_CARD

bed = [
(1, "Bed (home), top", BED_TOP + '<div class="d s mid">scrolls ↓</div>' + tabs("Bed"),
 "Same shape as Eight Sleep's Pod tab: one scroll of cards. Each card has the quick control on it and a › into its own screen."
 "<i>Temperature and Alarm are first because those are what you change most. Only your profile is here.</i>"),
(2, "Bed (home), scrolled", head()
 + card("Elevation", chips(["Flat", "Sleep", "Relax", "Read"], "Sleep"))
 + card("Audio", """<div class="r" style="margin-top:6px"><span><span class="k f">▶</span> Brown noise</span><span class="s">Vol ──●──</span></div>""")
 + """<div class="s">TOOLS</div><div class="two"><div class="b"><b>Nap</b><div class="s">Start now ›</div></div><div class="b"><b>Cool fast</b><div class="s">Start now ›</div></div></div>
<div class="two"><div class="b"><div class="s">BEDTIME</div><b>21:20 ›</b></div><div class="b"><div class="s">AWAY</div><b>Off <span class="sw o"></span></b></div></div>"""
 + tabs("Bed"),
 "The rest of the same scroll. Elevation and Audio are remotes for right now; what they do at bedtime is set inside each one."
 "<i>Elevation and Audio belong to the whole bed, so both profiles see the same state here.</i>"),
(3, "Profile picker", f"""<div class="dim" style="display:flex;flex-direction:column;gap:9px">{BED_TOP}</div>
<div class="menu"><div class="li"><span><b>Alex</b> · Left side</span><span>−5 ✓</span></div>
<div class="li"><span><b>Partner</b> · Right side</span><span>Off</span></div>
<div class="li"><span>+ Add profile</span><span></span></div>
<div class="li"><span>Edit profiles</span><span>›</span></div></div>{tabs("Bed")}""",
 "Tap your name, top left on both tabs. Pick another profile and the whole app switches to it until you switch back."
 "<i>Each phone remembers its own choice.</i>"),
]

def phase(name, when, value):
    return f'<div class="li"><span><b>{name}</b><div class="s">{when}</div></span><span><span class="k">−</span> <b style="display:inline-block;width:26px;text-align:center">{value}</b> <span class="k">+</span></span></div>'

controls = [
(4, "Temperature", back("Temperature", '<span class="sw"></span>')
 + '<div class="b" style="padding:2px 8px">' + phase("Bedtime", "from 21:20", "0") + phase("Night", "1 h after bedtime", "−5") + phase("Dawn", "4 h after that", "0") + "</div>"
 + """<div class="chart" style="height:46px"></div>
<div class="g"><div class="li"><span>Bedtime</span><b>21:20 ›</b></div><div class="li"><span>Start warming or cooling</span><span>30 min before ›</span></div><div class="li"><span>Turn off</span><span>30 min after alarm ›</span></div></div>
<div class="d s">We can't tell when you fall asleep yet, so Night and Dawn start by the clock.</div>""",
 "Three phases with − and +, the same as Eight Sleep. This is the whole temperature schedule; there is no separate routine screen."
 "<i>Decided: −10 to +10 by default, with degrees as a setting on each phone.</i>"),
(5, "Alarm", back("Alarm", '<span class="k f">Done</span>')
 + """<div class="huge" style="font-size:38px">06:30</div>
<div class="r">""" + "".join(f'<span class="k{" f" if i < 5 else ""}" style="padding:3px 7px">{d}</span>' for i, d in enumerate("MTWTFSS")) + """</div>
<div class="g"><div class="li"><span>Warm the bed first</span><span>30 min <span class="sw"></span></span></div><div class="li"><span>Wake temperature</span><span>+4 ›</span></div><div class="li"><span>Vibration</span><span>Gradual <span class="sw"></span></span></div><div class="li"><span>Sound</span><span>Chimes <span class="sw"></span></span></div><div class="li"><span>Base goes to</span><span>Flat ›</span></div></div>
<div class="d mid">+ Add another alarm</div>""",
 "Opens from the Alarm card. One alarm fills the screen; with more than one, this starts as a list and each row opens this."
 "<i>Open question: is one alarm with a day picker enough, or do you want a second for weekends?</i>"),
(6, "Alarm ringing", """<div style="margin-top:90px" class="mid s">Alex · alarm</div><div class="huge">06:30</div>
<div class="mid s">Bed is at +4</div>
<div style="margin-top:auto;display:flex;flex-direction:column;gap:10px"><div class="b mid" style="padding:16px;font-weight:700;font-size:15px">Snooze 9 min</div><div class="b mid" style="padding:16px;font-weight:700;font-size:15px;background:#1a1a1a;color:#fff">Stop</div></div>""",
 "Takes over the app. Rings on the phone whose profile it is."
 "<i>Your partner's alarm never takes over your phone.</i>"),
]

shared = [
(7, "Elevation", back("Elevation")
 + chips(["Flat", "Sleep", "Relax", "Read"], "Sleep")
 + """<div class="g"><div class="li"><span>Head</span><span>8° ─●────</span></div><div class="li"><span>Feet</span><span>4° ●─────</span></div></div>
<div class="d mid">Save as preset</div>
<div class="s">BY ITSELF</div>
<div class="g"><div class="li"><span>At bedtime</span><span>Sleep <span class="sw"></span></span></div><div class="li"><span>After the alarm</span><span>Flat <span class="sw"></span></span></div></div>
<div class="d s">One Base for the whole bed. Moving it here moves it for both of you.</div>""",
 "Presets and sliders on top for right now. Below, the two times it moves by itself, so you set it once."
 "<i>Open question: if both profiles set an At bedtime position, whose wins? My pick: whoever's bedtime came last.</i>"),
(8, "Audio", back("Audio")
 + """<div class="b r"><span><span class="k f">▶</span> <b>Brown noise</b></span><span class="s">Vol ──●──</span></div>
<div class="g"><div class="li"><span>Brown noise</span><span>✓</span></div><div class="li"><span>Rain</span><span></span></div><div class="li"><span>White noise</span><span></span></div><div class="li"><span>Ocean</span><span></span></div></div>
<div class="g"><div class="li"><span>Stop after</span><span>30 min ›</span></div></div>
<div class="s">BY ITSELF</div>
<div class="g"><div class="li"><span>At bedtime</span><span>Brown noise · 30 min <span class="sw"></span></span></div></div>
<div class="d s">One speaker for the whole bed.</div>""",
 "Play, pick a sound, set a timer. Below, what starts by itself at bedtime."),
(9, "Sleep", f"""<div class="r">{WHO}<span class="s">Last night</span><span style="min-width:30px"></span></div>
<div class="r">""" + "".join(f'<span class="k{" f" if i == 6 else ""}" style="padding:3px 7px">{d}</span>' for i, d in enumerate("TWTFSSM")) + """</div>
<div class="b"><div class="r"><div><div class="big">7 h 42</div><div class="s">In bed</div></div><div class="s" style="text-align:right">22:51 in<br>06:33 out</div></div><div class="chart" style="height:40px;margin-top:6px"></div></div>
<div class="s">BIOMETRICS · uncalibrated</div>
<div class="g"><div class="li"><span>Heart rate</span><b>56 bpm ›</b></div><div class="li"><span>Breath rate</span><b>13.8 / min ›</b></div><div class="li"><span>HRV · experimental</span><b>48 ms ›</b></div><div class="li"><span>Bed temperature</span><span>chart ›</span></div></div>""" + tabs("Sleep"),
 "Eight Sleep's report without the score, stages, sleep debt or coaching: we don't measure those. A day strip, time in bed, then each biometric opens its chart."
 "<i>There is no Home tab. That feed was scores and insights we can't produce.</i>"),
]

rest = [
(10, "Settings (the gear)", back("Settings")
 + """<div class="s">PROFILES</div>
<div class="g"><div class="li"><span><b>Alex</b> · Left side</span><span>This phone ›</span></div><div class="li"><span><b>Partner</b> · Right side</span><span>›</span></div><div class="li"><span>+ Add profile</span><span></span></div></div>
<div class="s">THIS PHONE</div>
<div class="g"><div class="li"><span>Temperature shown as</span><span>−10 to +10 ›</span></div></div>
<div class="s">THE BED</div>
<div class="g"><div class="li"><span>Hub</span><span>Connected · v0.1 ›</span></div><div class="li"><span>Pair another phone</span><span>QR ›</span></div><div class="li"><span>Update</span><span>Up to date</span></div><div class="li"><span>Prime the water</span><span>›</span></div><div class="li"><span>Export data</span><span>›</span></div></div>""",
 "Behind the gear on the Bed tab, not a tab of its own. Profiles, then what belongs to this phone, then what belongs to the bed."),
(11, "Add or edit a profile", """<div class="r"><span class="k">Cancel</span><b>Profile</b><span class="k f">Done</span></div>
<div class="g"><div class="li"><span>Name</span><b>Alex</b></div></div>
<div class="s">THIS PROFILE SLEEPS ON</div>
<div class="r"><span class="k f">Left side</span><span class="k">Right side</span><span class="k">Both sides</span></div>
<div class="d s">Both sides: the whole bed follows this profile. A profile on a side you take over is paused, not deleted, and comes back when you give the side up.</div>
<div class="g"><div class="li"><span>Copy settings from</span><span>Partner ›</span></div><div class="li"><span>Alarms ring on this phone</span><span class="sw"></span></div></div>
<div class="d mid" style="margin-top:auto">Delete profile</div>""",
 "A profile is a name plus where it sleeps: left, right or both."
 "<i>Open question: when you pick Both sides (partner away), should the other profile pause by itself, as drawn?</i>"),
(12, "First run", """<div class="b"><b>1 · Find the hub</b><div class="s">Looks on the home network. Shows it when found.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>2 · Pair</b><div class="s">Scan the QR from the Mac installer or another paired phone.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>3 · Your profile</b><div class="s">Pick an existing one or add yours: name, then Left, Right or Both sides.</div></div>
<div class="mid s">↓</div>
<div class="b"><b>4 · Your night</b><div class="s">Bedtime and alarm time. Phases start at 0, −2, 0.</div></div>
<div class="d s" style="margin-top:auto">Then straight to Bed, locked to the profile from step 3.</div>""",
 "Four steps, once per phone. Step 3 is what locks the app to you."),
]

boards = [
    ("1-bed", "1 · Bed", "Home. One scroll of cards for your profile, modelled on Eight Sleep's Pod tab.", bed),
    ("2-temperature-and-alarm", "2 · Temperature and alarm", "The two things you change most, each one tap from home.", controls),
    ("3-base-audio-sleep", "3 · Elevation, audio and sleep", "Set once and they run at bedtime. Then how the night went.", shared),
    ("4-setup", "4 · Setup", "Settings, profiles and first run.", rest),
]
for file, title, sub, frames in boards:
    with open(f"{file}.html", "w") as out:
        out.write(page(title, sub, frames))
