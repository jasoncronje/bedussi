"""Writes the mockup boards for direction F as HTML. Run: python3 build.py"""

CSS = """
:root{--canvas:oklch(0.15 0.004 260);--bg:oklch(0.125 0.01 258);--line:oklch(1 0 0 / .1);--tick:oklch(1 0 0 / .28);--ink:oklch(0.97 0.004 250);--dim:oklch(0.72 0.012 255);--faint:oklch(0.54 0.012 255);--cool:oklch(0.76 0.12 232);--warm:oklch(0.8 0.13 62)}
*{box-sizing:border-box;margin:0}
body{background:var(--canvas);font-family:-apple-system,"SF Pro Text",system-ui,sans-serif;color:var(--ink);padding:40px;font-variant-numeric:tabular-nums}
.board{display:flex;gap:40px;align-items:flex-start}.col{width:390px}
.note{margin-top:18px;font-size:14px;line-height:1.45;color:oklch(0.66 0.008 90)}.note b{color:oklch(0.96 0.005 90);font-weight:600}
.phone{width:390px;height:844px;border-radius:54px;position:relative;overflow:hidden;outline:1px solid oklch(0.32 0.006 260);background:var(--bg)}
.wash{position:absolute;inset:0 0 auto 0;height:360px;background:linear-gradient(180deg,oklch(0.3 0.09 240 / .5),transparent)}
.status{position:absolute;inset:0 0 auto 0;height:54px;display:flex;justify-content:space-between;align-items:flex-end;padding:0 34px 8px;font-size:15px;font-weight:600}
.status i{width:26px;height:12px;border:1.5px solid oklch(1 0 0 / .7);border-radius:4px;position:relative}
.status i::after{content:"";position:absolute;inset:1.5px 6px 1.5px 1.5px;background:oklch(1 0 0 / .7);border-radius:1.5px}
.home{position:absolute;left:50%;bottom:8px;width:134px;height:5px;margin-left:-67px;border-radius:3px;background:oklch(1 0 0 / .55)}
.body{position:absolute;inset:62px 0 0 0;padding:0 16px}
.top{display:flex;justify-content:space-between;align-items:center;height:40px}
.who{font-size:17px;font-weight:600}.who span{color:var(--faint);font-weight:400;margin-left:6px}
.lab{font-size:11px;font-weight:600;letter-spacing:.09em;text-transform:uppercase;color:var(--faint)}
.hero{display:flex;justify-content:space-between;align-items:flex-end;margin-top:22px}
.big{font-size:112px;font-weight:200;line-height:.86;letter-spacing:-.045em;margin-left:-4px}
.state{font-size:15px;color:var(--cool);margin-top:12px}.state span{color:var(--dim)}
.pm{display:flex;gap:8px}
.pm div{width:60px;height:60px;border:1px solid var(--tick);border-radius:10px;display:grid;place-items:center;font-size:28px;font-weight:200}
svg text{font:500 10px -apple-system,system-ui,sans-serif;letter-spacing:.04em;fill:var(--faint)}
.scale{display:block;margin-top:22px;overflow:visible}
.night{display:block;margin-top:26px;overflow:visible}
.row{display:flex;justify-content:space-between;align-items:center;border-top:1px solid var(--line);padding:15px 0}
.row .v{font-size:28px;font-weight:300;letter-spacing:-.02em;line-height:1;margin-top:7px}
.row p{font-size:13px;color:var(--dim);margin-top:6px}.row p b{color:var(--warm);font-weight:500}
.sw{width:44px;height:26px;border-radius:13px;background:var(--ink);position:relative;flex:none}
.sw::after{content:"";position:absolute;top:3px;right:3px;width:20px;height:20px;border-radius:10px;background:var(--bg)}
.sw.off{background:none;border:1px solid var(--tick)}.sw.off::after{right:auto;left:2px;top:2px;background:var(--faint)}
.seg{display:flex;gap:22px;margin-top:9px;font-size:17px;color:var(--faint)}
.seg b{color:var(--ink);font-weight:500;box-shadow:0 7px 0 -5px var(--ink)}
.ch{color:var(--faint);font-size:18px;font-weight:300}
.sec{margin-top:26px;padding-bottom:10px}
.li{display:flex;justify-content:space-between;align-items:center;border-top:1px solid var(--line);padding:15px 0;font-size:17px}
.li small{display:block;font-size:13px;color:var(--dim);margin-top:3px}.li span{color:var(--dim)}
.play{width:0;height:0;border-left:15px solid var(--ink);border-top:9px solid transparent;border-bottom:9px solid transparent}
.vol{height:2px;background:var(--tick);margin:2px 0 16px;position:relative}
.vol::before{content:"";position:absolute;inset:0 58% 0 0;background:var(--ink)}
.vol::after{content:"";position:absolute;left:42%;top:-5px;width:2px;height:12px;background:var(--ink)}
.tabs{position:absolute;inset:auto 0 0 0;height:84px;border-top:1px solid var(--line);background:oklch(0.125 0.01 258 / .92);display:grid;grid-template-columns:1fr 1fr;padding-top:14px;text-align:center;font-size:11px;font-weight:600;letter-spacing:.09em;text-transform:uppercase;color:var(--faint)}
.tabs b{color:var(--ink);font-weight:600}.tabs b::before{content:"";display:block;width:18px;height:2px;background:var(--ink);margin:-15px auto 13px}

.ph3{display:grid;grid-template-columns:repeat(3,1fr);margin-top:34px;border-top:1px solid var(--line)}
.ph3 div{padding:14px 0 0;font-size:13px;color:var(--faint)}
.ph3 b{display:block;font-size:22px;font-weight:300;color:var(--dim);margin-top:5px}
.ph3 .on{color:var(--ink);box-shadow:0 -1px 0 var(--ink)}.ph3 .on b{color:var(--ink)}
.hero2{text-align:center;margin-top:44px}
.hero2 .big{font-size:128px;margin:14px 0 0}
.keys{display:grid;grid-template-columns:1fr 1fr;gap:10px;margin-top:30px}
.keys div{height:64px;border:1px solid var(--tick);border-radius:10px;display:grid;place-items:center;font-size:30px;font-weight:200}

.board{gap:40px}
.nav{display:grid;grid-template-columns:70px 1fr 70px;align-items:center;height:40px;font-size:17px}
.nav b{text-align:center;font-weight:600}.nav span{color:var(--dim)}.nav span:last-child{text-align:right;color:var(--ink);font-weight:600}
.st{display:flex;align-items:center;gap:0}
.st i{width:44px;height:44px;border:1px solid var(--tick);border-radius:10px;display:grid;place-items:center;font-style:normal;font-size:22px;font-weight:200}
.st b{width:52px;text-align:center;font-size:22px;font-weight:300}
.days{display:flex;justify-content:space-between;margin-top:28px;font-size:15px;font-weight:600;color:var(--faint)}
.days b{color:var(--ink);box-shadow:0 8px 0 -6px var(--ink)}
.time{font-size:96px;font-weight:200;letter-spacing:-.04em;line-height:1;text-align:center;margin-top:36px}
.key{height:64px;border:1px solid var(--tick);border-radius:10px;display:grid;place-items:center;font-size:17px;font-weight:600}
.key.f{background:var(--ink);color:var(--bg);border-color:var(--ink)}
.warmwash{position:absolute;inset:0;background:linear-gradient(180deg,transparent 30%,oklch(0.5 0.13 55 / .5))}
.dimmed{opacity:.3}
.sheet{position:absolute;left:16px;right:16px;top:104px;background:oklch(0.19 0.012 258);border:1px solid var(--line);border-radius:10px;padding:0 16px}
.sheet .li:first-child{border-top:0}
.ok{color:var(--ink)!important}
.sl{display:flex;align-items:center;gap:14px;border-top:1px solid var(--line);padding:18px 0;font-size:17px}
.sl span{width:46px}.sl b{width:34px;text-align:right;font-weight:400;color:var(--dim)}
.sl .vol{flex:1;margin:0}
.two{display:grid;grid-template-columns:1fr 1fr;margin-top:30px}
.two .v{font-size:44px;font-weight:200;letter-spacing:-.03em;line-height:1;margin-top:8px}
.two p{font-size:13px;color:var(--dim);margin-top:6px}
"""

STATUS = '<div class="status"><span>23:41</span><i></i></div>'
TOP = """<div class="top"><div class="who">Alex<span>⌄</span></div><svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/></svg></div>

"""
TABS_BED = '<div class="tabs"><b>Bed</b><span>Sleep</span></div><div class="home"></div>'
TABS_SLEEP = '<div class="tabs"><span>Bed</span><b>Sleep</b></div><div class="home"></div>'
HOME = '<div class="home"></div>'
SW, OFF, CH = '<div class="sw"></div>', '<div class="sw off"></div>', '<span class="ch">›</span>'

def nav(title, left="‹", right=""):
    return f'<div class="nav"><span>{left}</span><b>{title}</b><span>{right}</span></div>'

def li(name, value="", sub=""):
    sub = f"<small>{sub}</small>" if sub else ""
    value = value if value.startswith("<") else f"<span>{value}</span>"
    return f'<div class="li"><div>{name}{sub}</div>{value}</div>'

def sec(name):
    return f'<div class="sec"><div class="lab">{name}</div></div>'

def step(name, sub, value):
    return li(name, f'<div class="st"><i>−</i><b>{value}</b><i>+</i></div>', sub)

def phone(body, foot=HOME, wash=""):
    return f'<div class="phone">{wash}{STATUS}<div class="body">{body}</div>{foot}</div>'

def page(title, frames):
    cols = "".join(f'<div class="col">{p}<p class="note"><b>{n}</b> {t}</p></div>' for n, t, p in frames)
    return f'<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><style>{CSS}</style></head><body><div class="board">{cols}</div></body></html>'

WASH = '<div class="wash"></div>'
ALARM_ROW = '<div class="row"{st}><div><div class="lab">Alarm</div><div class="v">06:30</div><p>Weekdays · in 6 h 49 min</p></div>' + SW + "</div>"
BED_TOP = TOP + """<div class="hero2"><div class="lab">Left side</div><div class="big">−5</div><div class="state">Cooling <span>· bed is at −3</span></div></div>
<div class="keys"><div>−</div><div>+</div></div>
<div class="ph3"><div>Bedtime<b>0</b></div><div class="on">Night<b>−5</b></div><div>Dawn<b>0</b></div></div>""" + ALARM_ROW.format(st=' style="margin-top:26px"')

bed = [
("Bed, top.", "The number, minus, plus, the three phases, the next alarm.", phone(BED_TOP, TABS_BED, WASH)),
("Bed, scrolled.", "One plain list. Each row opens its own screen.", phone(TOP + ALARM_ROW.format(st=' style="border-top:0;margin-top:14px"')
  + '<div class="row"><div><div class="lab">Elevation</div><div class="seg"><span>Flat</span><b>Sleep</b><span>Relax</span><span>Read</span></div></div>' + CH + "</div>"
  + '<div class="row"><div><div class="lab">Audio</div><div class="v" style="font-size:22px;font-weight:400">Brown noise</div><p>Starts at bedtime</p></div><div class="play"></div></div>'
  + li("Bedtime", "21:20 ›") + li("Nap", "Start ›") + li("Cool fast", "Start ›") + li("Away", OFF), TABS_BED)),
("Profile picker.", "Tap your name. The app switches to that profile until you switch back.", phone(
  f'<div class="dimmed">{BED_TOP}</div><div class="sheet" style="top:42px">' + li("Alex", '<span class="ok">✓</span>', "Left side · −5") + li("Partner", "", "Right side · off") + li("Add profile", "+") + "</div>", TABS_BED, WASH)),
]

controls = [
("Temperature.", "The three phases and when they start. Opens from the phases on Bed.", phone(
  nav("Temperature") + '<div style="height:14px"></div>' + step("Bedtime", "from 21:20", "0").replace('class="li"', 'class="li" style="border-top:0"', 1) + step("Night", "1 h after bedtime", "−5") + step("Dawn", "4 h after that", "0")
  + sec("Timing") + li("Bedtime", "21:20 ›") + li("Start early", "30 min before ›") + li("Turn off", "30 min after alarm ›"))),
("Alarms.", "Several per profile. The switch turns one off without losing it.", phone(
  nav("Alarms", right="+") + '<div class="row" style="border-top:0;margin-top:14px"><div><div class="v">06:30</div><p>Weekdays</p></div>' + SW + "</div>"
  + '<div class="row"><div><div class="v" style="color:var(--faint)">08:30</div><p>Sat, Sun</p></div>' + OFF + "</div>")),
("Alarm.", "Everything one alarm does.", phone(
  nav("Alarm", "Cancel", "Done") + '<div class="time">06:30</div><div class="days"><b>M</b><b>T</b><b>W</b><b>T</b><b>F</b><span>S</span><span>S</span></div><div style="height:26px"></div>'
  + li("Warm the bed first", SW, "From 06:00, to +4") + li("Vibration", SW, "Gradual") + li("Sound", SW, "Chimes") + li("Base", "Flat ›") + li("Delete alarm", ""))),
]

shared = [
("Alarm ringing.", "Takes over the phone whose profile it is.", phone(
  '<div class="lab" style="text-align:center;margin-top:150px">Alex · alarm</div><div class="time" style="font-size:128px;margin-top:18px">06:30</div>'
  + '<div style="position:absolute;left:16px;right:16px;bottom:54px;display:grid;gap:10px"><div class="key">Snooze 9 min</div><div class="key f">Stop</div></div>', HOME, '<div class="warmwash"></div>')),
("Elevation.", "Move it now on top. Below, when it moves by itself.", phone(
  nav("Elevation") + '<div class="seg" style="margin-top:26px;justify-content:space-between;font-size:20px"><span>Flat</span><b>Sleep</b><span>Relax</span><span>Read</span></div><div style="height:26px"></div>'
  + '<div class="sl"><span>Head</span><div class="vol"></div><b>8°</b></div><div class="sl"><span>Feet</span><div class="vol"></div><b>4°</b></div>'
  + sec("By itself") + li("At bedtime", SW, "Sleep") + li("After the alarm", SW, "Flat"))),
("Audio.", "Play now on top. Below, what starts at bedtime.", phone(
  nav("Audio") + '<div class="row" style="border-top:0;margin-top:14px"><div><div class="v" style="font-size:28px">Brown noise</div><p>Playing · stops in 24 min</p></div><div class="play"></div></div><div class="vol"></div>'
  + li("Brown noise", '<span class="ok">✓</span>') + li("Rain") + li("White noise") + li("Ocean") + li("Stop after", "30 min ›")
  + sec("By itself") + li("At bedtime", SW, "Brown noise · 30 min"))),
]

rest = [
("Sleep.", "Your nights only. Each row opens its chart.", phone(
  TOP + '<div class="days" style="margin-top:18px"><span>T</span><span>W</span><span>T</span><span>F</span><span>S</span><span>S</span><b>M</b></div>'
  + '<div class="hero2" style="margin-top:36px"><div class="lab">In bed</div><div class="big" style="font-size:96px">7:42</div><div class="state"><span>22:51 to 06:33</span></div></div><div style="height:30px"></div>'
  + li("Heart rate", "56 bpm ›") + li("Breath rate", "13.8 / min ›") + li("HRV", "48 ms ›", "Experimental") + li("Bed temperature", "›"), TABS_SLEEP)),
("Settings.", "Behind the icon top right on Bed.", phone(
  nav("Settings") + sec("Profiles").replace("margin-top:26px", "") + li("Alex", "›", "Left side · this phone") + li("Partner", "›", "Right side") + li("Add profile", "+")
  + sec("This phone") + li("Temperature", "−10 to +10 ›")
  + sec("The bed") + li("Hub", "Connected ›") + li("Pair another phone", "›") + li("Prime the water", "›") + li("Export data", "›"))),
("Profile.", "A name and where it sleeps.", phone(
  nav("Profile", "Cancel", "Done") + '<div style="height:14px"></div>' + li("Name", "Alex").replace('class="li"', 'class="li" style="border-top:0"', 1)
  + sec("Sleeps on") + '<div class="seg" style="justify-content:space-between;border-top:1px solid var(--line);padding:18px 0;margin:0"><b>Left side</b><span>Right side</span><span>Both sides</span></div>'
  + li("Alarms ring on this phone", SW) + li("Copy settings from", "Partner ›") + li("Delete profile", ""))),
]

for file, frames in [("f1-bed", bed), ("f2-temperature-and-alarms", controls), ("f3-ringing-elevation-audio", shared), ("f4-sleep-and-setup", rest)]:
    with open(f"{file}.html", "w") as out:
        out.write(page("Bedussi F", frames))
