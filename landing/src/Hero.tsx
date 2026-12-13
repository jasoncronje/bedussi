import { useCallback, useEffect, useRef, useState, type CSSProperties } from 'react'
import { Collapse, Count, Phone, Prompt, Stage, States, Window, type Act } from './kit'
import './hero.css'

// Bedussi's hero, a device pair on the page's navy ground. The hub's log is
// the hero window, pinned top-left and running off the bottom; the phone
// straddles its right edge over the log's empty margin. On its own it plays
// one story: a finger taps cooler twice, then warmer twice, and the hub logs
// each command exactly as bedussi-hub writes it (api.rs: `command {cmd:?}
// done`). The log is a conveyor: each loop appends the same four lines, so
// the window reads the same at every seam.
//
// The keys are real buttons. The first press stops the story and hands the
// phone to the visitor: each press logs the command the app would send, and
// the bed follows the set level a step at a time.

/** A command the hub logs: a level, or the side's power. */
type Cmd = { level: number } | { power: boolean }
type Line = Cmd & { id: number; open: boolean }
type S = {
  level: number
  /** What the bed has reached; trails the set level so the status reads "Cooling". */
  bed: number
  /** The side's power; off, the bed stops and the keys rest. */
  on: boolean
}

// The app's range, −10 to +10; the hub's levels are ten times that
const MIN = -10
const MAX = 10

// One loop's lines: two taps cooler, two warmer
const PATTERN = [-3, -4, -3, -2]

const WINDOW = { wide: 14, compact: 4 }

// The opening log is the tail of the pattern repeated: after a loop appends
// the pattern again, the last lines read exactly as these do. The log lives
// outside the scene state: it only ever grows, so the loop needs no reset
// for it.
const OPENING: Line[] = Array.from({ length: 5 }, () => PATTERN)
  .flat()
  .slice(-WINDOW.wide - 2)
  .map((level, i) => ({ id: i, level, open: true }))

const initial: S = { level: -2, bed: -2, on: true }

type Logger = (cmd: Cmd) => Promise<void>

// The app's sky, from ios/Bedussi/Design/SkyPalette.swift (dark) and
// Mood.temperature: any set level reads cool or warm at once and deepens
// toward the limit; 0 is neutral.
const SKY = {
  neutral: [0x0b0b0e, 0x1b1c21, 0x2c2d34, 0x101114],
  cool: [0x060a1e, 0x122a7c, 0x2f62d6, 0x0a1232],
  warm: [0x180506, 0x7a1410, 0xd0342a, 0x230708],
}
const ACCENT = { neutral: [0xc9ccd6], cool: [0x6aa2ff], warm: [0xff8a78] }
const mixHex = (a: number, b: number, t: number) => {
  const ch = (n: number, s: number) => (n >> s) & 0xff
  const c = (s: number) => Math.round(ch(a, s) + (ch(b, s) - ch(a, s)) * t)
  return `rgb(${c(16)}, ${c(8)}, ${c(0)})`
}
function skyFor(level: number): CSSProperties {
  const side = level < 0 ? 'cool' : 'warm'
  const t = level === 0 ? 0 : 0.4 + 0.6 * Math.min(Math.abs(level) / 10, 1)
  const [d, b, a, c] = SKY.neutral.map((n, i) => mixHex(n, SKY[side][i], t))
  return {
    ['--sky-a' as string]: a,
    ['--sky-b' as string]: b,
    ['--sky-c' as string]: c,
    ['--sky-d' as string]: d,
    ['--sky-accent' as string]: mixHex(ACCENT.neutral[0], ACCENT[side][0], level === 0 ? 0 : 1),
  }
}

const minus = (n: number) => (n < 0 ? `−${-n}` : `${n}`)

const statusOf = ({ level, bed, on }: S) =>
  !on ? 'Bed is off' : level === bed ? `Bed at ${minus(bed)}` : `${level < bed ? 'Cooling' : 'Warming'} · bed at ${minus(bed)}`

// Every status the side can show, so the line holds one box and only crossfades
const STATE_NODES: Record<string, string> = {}
for (let bed = MIN; bed <= MAX; bed++)
  for (const level of [bed - 1, bed, bed + 1]) {
    const t = statusOf({ level, bed, on: true })
    STATE_NODES[t] = t
  }
STATE_NODES['Bed is off'] = 'Bed is off'

/** A level whose digits roll; the minus hangs off the left so the digits center. */
function Level({ value, duration = 260 }: { value: number; duration?: number }) {
  return (
    <span className="bh-level">
      <span className="bh-level__sign" data-show={value < 0 || undefined} aria-hidden>
        −
      </span>
      <Count value={Math.abs(value)} duration={duration} aria-label={minus(value)} />
    </span>
  )
}

async function tap(a: Act<S>, log: Logger, key: 'cooler' | 'warmer', level: number) {
  await a.click(key)
  a.put({ level })
  await a.wait(260)
  await log({ level })
  await a.wait(300)
}

async function play(a: Act<S>, log: Logger) {
  await a.wait(900)
  await tap(a, log, 'cooler', -3)
  await a.wait(700)
  await tap(a, log, 'cooler', -4)
  await a.wait(900)
  // The bed starts to follow
  a.put({ bed: -3 })
  await a.wait(1600)
  a.mark('payoff')
  await a.wait(1200)
  await tap(a, log, 'warmer', -3)
  await a.wait(700)
  await tap(a, log, 'warmer', -2)
  await a.wait(800)
  a.put({ bed: -2 })
  await a.move('rest')
  await a.wait(1400)
}

/** One line of the hub's journal, as bedussi-hub logs a direct command. */
function LogLine({ line }: { line: Line }) {
  return (
    <div className="bh-line">
      <span className="bh-dim bh-unit">bedussi-hub: </span>
      <span>
        command{' '}
        {'level' in line ? (
          <>
            <span className="bh-cmd">SetLevel</span> {'{'} zone: Left, level: <span className="bh-num">{line.level * 10}</span> {'}'}
          </>
        ) : (
          <>
            <span className="bh-cmd">SetPower</span> {'{'} zone: Left, is_on: <span className="bh-num">{String(line.power)}</span> {'}'}
          </>
        )}{' '}
        <span className="bh-ok">done</span>
      </span>
    </div>
  )
}

function Log({ lines, show }: { lines: Line[]; show: number }) {
  // Keep two lines above the window mounted so they scroll away, not vanish
  const kept = lines.slice(-(show + 2))
  return (
    <div className="bh-log" style={{ height: show * 22 }}>
      <div className="bh-log__track">
        {kept.map((l) => (
          <Collapse key={l.id} open={l.open}>
            <LogLine line={l} />
          </Collapse>
        ))}
      </div>
    </div>
  )
}

function App({ s, layout, onStep, onPower }: { s: S; layout: 'wide' | 'compact'; onStep: (step: -1 | 1) => void; onPower: () => void }) {
  const shown = s.level
  const status = statusOf(s)
  return (
    <div className="bh-app">
      <div className="bh-head">
        <span>Me</span>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
          <path d="M3 5.5 7 9.5l4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        <button type="button" className="bh-power" data-target="power" data-on={s.on || undefined} aria-label={s.on ? 'Turn the bed off' : 'Turn the bed on'} aria-pressed={s.on} onClick={onPower}>
          <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden>
            <path d="M9 2.5v6M5.2 5a5.5 5.5 0 1 0 7.6 0" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          </svg>
        </button>
      </div>
      <div className="bh-dial">
        <button type="button" className="bh-key" data-target="cooler" aria-label="Cooler" disabled={!s.on || shown <= MIN} onClick={() => onStep(-1)}>
          <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden>
            <path d="M5 11h12" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
          </svg>
        </button>
        <div className="bh-number">
          <States value={s.on ? 'on' : 'off'} states={{ on: <Level value={shown} />, off: <span className="bh-off">Off</span> }} />
        </div>
        <button type="button" className="bh-key" data-target="warmer" aria-label="Warmer" disabled={!s.on || shown >= MAX} onClick={() => onStep(1)}>
          <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden>
            <path d="M5 11h12M11 5v12" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
          </svg>
        </button>
      </div>
      <div className="bh-status">
        <States value={status} states={STATE_NODES} />
      </div>
      <div className="bh-panel">
        <div className="bh-panel__head">
          <span>Tonight</span>
        </div>
        <div className="bh-phases">
          {[
            { name: 'Bedtime', level: 0 },
            { name: 'Night', level: shown, on: true },
            { name: 'Dawn', level: 0 },
          ].map((p) => (
            <div key={p.name} className="bh-phase" data-on={p.on || undefined}>
              <span className="bh-phase__value">
                <Level value={p.level} />
              </span>
              <span className="bh-phase__rule" />
              <span className="bh-phase__name">{p.name}</span>
            </div>
          ))}
        </div>
      </div>
      {layout === 'wide' && (
        <div className="bh-panel">
          <div className="bh-panel__head">
            <span>Alarm</span>
          </div>
          <div className="bh-alarm">
            <span className="bh-alarm__time">6:30 AM</span>
            <span className="bh-switch" aria-hidden />
          </div>
        </div>
      )}
    </div>
  )
}

export default function Hero() {
  const [log, setLog] = useState(OPENING)
  const next = useRef(OPENING.length)
  // A new line mounts closed, then opens, so it grows in and carries the log up
  const append = useCallback<Logger>(async (cmd) => {
    const id = next.current++
    setLog((l) => [...l.slice(-40), { ...cmd, id, open: false }])
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
    setLog((l) => l.map((x) => (x.id === id ? { ...x, open: true } : x)))
  }, [])
  const script = useCallback((a: Act<S>) => play(a, append), [append])

  // The scene the story is showing, so a visitor's first press starts from it
  const scene = useRef<S>(initial)
  // Null while the story plays; the visitor's side once they press a key
  const [live, setLive] = useState<S | null>(null)

  const step = useCallback(
    (dir: -1 | 1) => {
      const from = live ?? scene.current
      const level = Math.max(MIN, Math.min(MAX, from.level + dir))
      if (!from.on || level === from.level) return
      setLive({ ...from, level })
      void append({ level })
    },
    [live, append],
  )

  // The power key sends setPower, as the app's Off does
  const power = useCallback(() => {
    const from = live ?? scene.current
    const on = !from.on
    setLive({ ...from, on })
    void append({ power: on })
  }, [live, append])

  // The bed follows the set level a step at a time
  useEffect(() => {
    if (!live || !live.on || live.bed === live.level) return
    const id = window.setTimeout(() => setLive((s) => s && { ...s, bed: s.bed + Math.sign(s.level - s.bed) }), 1400)
    return () => window.clearTimeout(id)
  }, [live])

  return (
    <Stage<S>
      width={960}
      height={470}
      compact={{ below: 720, width: 358, height: 560 }}
      theme="dark"
      initial={initial}
      poster={{ level: -4, bed: -3, on: true }}
      script={live ? undefined : script}
      cursor={live ? undefined : { at: { wide: { x: 760, y: 440 }, compact: { x: 300, y: 330 } }, style: 'touch' }}
      className="bh"
    >
      {(s, _rect, layout) => {
        if (!live) scene.current = s
        return (
          <>
            <Window chrome="terminal" title="root@pod — ssh" className="bh-term">
              <Prompt path="~">journalctl -fu bedussi-hub -o cat</Prompt>
              <Log lines={log} show={WINDOW[layout]} />
            </Window>
            <Phone width={layout === 'compact' ? 326 : 340} frame="pro" dark className="bh-phone" time="10:41" style={skyFor((live ?? s).on ? (live ?? s).level : 0)}>
              <App s={live ?? s} layout={layout} onStep={step} onPower={power} />
            </Phone>
            <span className="bh-rest" data-target="rest" />
          </>
        )
      }}
    </Stage>
  )
}
