import { useCallback, useRef, useState } from 'react'
import { Collapse, Count, Phone, Prompt, Stage, States, Window, type Act } from './kit'
import './hero.css'

// Bedussi's hero, a device pair on the page's navy ground. The hub's log is
// the hero window, pinned top-left and running off the bottom; the phone
// straddles its right edge over the log's empty margin. One story: a finger
// taps cooler twice on the app, the hub logs each command from the phone's
// home-network address and the bed acknowledges, then warmer twice brings the
// side back. The log is a conveyor: each loop appends the same eight lines,
// so the window at the end is the window at the start and the seam is a snap
// to identical text.

type Line = { id: number; kind: 'req' | 'ack'; level: number; open: boolean }
type S = {
  level: number
  /** What the bed has reached; trails the set level so the status reads "Cooling". */
  bed: number
}

const PHONE_IP = '192.168.1.23'

// One loop's lines: two taps cooler, two warmer, each a request and an ack.
const PATTERN: Array<Omit<Line, 'id' | 'open'>> = [-3, -4, -3, -2].flatMap((level) => [
  { kind: 'req' as const, level },
  { kind: 'ack' as const, level },
])

const WINDOW = { wide: 14, compact: 4 }

// The opening log is the tail of the pattern repeated: after a loop appends
// the pattern again, the last fourteen lines read exactly as these do.
// The log lives outside the scene state: it only ever grows, so the loop
// needs no reset for it, and the window shows the same text at every seam.
const OPENING: Line[] = [...PATTERN, ...PATTERN].slice(-WINDOW.wide - 2).map((l, i) => ({ ...l, id: i, open: true }))

const initial: S = { level: -2, bed: -2 }

type Logger = (kind: Line['kind'], level: number) => Promise<void>

const minus = (n: number) => (n < 0 ? `−${-n}` : `${n}`)

// Every status the loop passes through, so the line holds one box and only crossfades
const STATUSES = ['Bed at −2', 'Bed at −3', 'Cooling · bed at −2', 'Cooling · bed at −3', 'Warming · bed at −3']
const STATE_NODES = Object.fromEntries(STATUSES.map((t) => [t, t])) as Record<string, string>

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
  await a.wait(220)
  await log('req', level)
  await a.wait(380)
  await log('ack', level)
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

function LogLine({ line }: { line: Line }) {
  const lvl = minus(line.level * 10)
  if (line.kind === 'req') {
    return (
      <div className="bh-line">
        <span className="bh-dim">{PHONE_IP}</span>
        <span className="bh-dim">POST /v1/commands</span>
        <span>setLevel left {lvl}</span>
        <span className="bh-ok">200</span>
      </div>
    )
  }
  return (
    <div className="bh-line">
      <span className="bh-dim bh-arrow">bed</span>
      <span>level left {lvl}</span>
      <span className="bh-ok">ack</span>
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

function App({ s, layout }: { s: S; layout: 'wide' | 'compact' }) {
  const shown = s.level
  const status = shown === s.bed ? `Bed at ${minus(s.bed)}` : `${shown < s.bed ? 'Cooling' : 'Warming'} · bed at ${minus(s.bed)}`
  return (
    <div className="bh-app">
      <div className="bh-head">
        <span>Me</span>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
          <path d="M3 5.5 7 9.5l4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </div>
      <div className="bh-dial">
        <button className="bh-key" data-target="cooler" aria-label="Cooler">
          <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden>
            <path d="M5 11h12" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
          </svg>
        </button>
        <div className="bh-number">
          <Level value={shown} />
        </div>
        <button className="bh-key" data-target="warmer" aria-label="Warmer">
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
          <span className="bh-switch" aria-hidden />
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
  const append = useCallback<Logger>(async (kind, level) => {
    const id = next.current++
    setLog((l) => [...l.slice(-40), { id, kind, level, open: false }])
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
    setLog((l) => l.map((x) => (x.id === id ? { ...x, open: true } : x)))
  }, [])
  const script = useCallback((a: Act<S>) => play(a, append), [append])
  return (
    <Stage<S>
      width={960}
      height={470}
      compact={{ below: 720, width: 358, height: 560 }}
      theme="dark"
      initial={initial}
      poster={{ level: -4, bed: -3 }}
      script={script}
      cursor={{ at: { wide: { x: 760, y: 440 }, compact: { x: 300, y: 330 } }, style: 'touch' }}
      className="bh"
    >
      {(s, _rect, layout) => (
        <>
          <Window chrome="terminal" title="root@pod — ssh" className="bh-term">
            <Prompt path="~">journalctl -fu bedussi-hub -o cat</Prompt>
            <Log lines={log} show={WINDOW[layout]} />
          </Window>
          <Phone width={layout === 'compact' ? 326 : 340} frame="pro" dark className="bh-phone" time="10:41">
            <App s={s} layout={layout} />
          </Phone>
          <span className="bh-rest" data-target="rest" />
        </>
      )}
    </Stage>
  )
}
