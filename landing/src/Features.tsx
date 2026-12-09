import { useEffect, useRef, useState, type ReactNode } from 'react'
import { BedDouble, Check, CloudOff, Cpu, Lock, Smartphone } from 'lucide-react'
import { Count, useReducedMotion } from './kit'
import './features.css'

// The features section as a ruled bento: one rounded container, 1px rules,
// mixed spans. Nothing here is a window: the page's hero already carries the
// one terminal and the one phone.
//
//   Tile      Span   Kind        The one thing                          Moves
//   Local     2 × 1  Diagram     phone, hub and Pod inside your network  a packet runs phone → hub → Pod
//   Paired    1 × 1  Object      the pairing QR code and its pin         the pin badge settles on
//   Small     1 × 1  Stat        the hub program's size                  the number counts up
//   Works     2 × 1  Component   what works today, and what's next      the ticks land in order
//   Stop      1 × 1  Component   restore.sh and its real last line       the output prints
//   Before    2 × 1  Statement   the warning, in the warm color          holds still
//
// Each tile plays its one beat once, as the grid scrolls in, 110ms after
// the one before it in reading order.

const STEP = 110

const REPO = 'https://github.com/jasoncronje/bedussi'

function useSeen<T extends Element>() {
  const ref = useRef<T>(null)
  const reduced = useReducedMotion()
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    if (reduced) return setSeen(true)
    const el = ref.current
    if (!el) return
    const io = new IntersectionObserver(
      ([e]) => {
        if (!e.isIntersecting) return
        io.disconnect()
        setSeen(true)
      },
      { threshold: 0.25 },
    )
    io.observe(el)
    return () => io.disconnect()
  }, [reduced])
  return [ref, seen] as const
}

function Tile({ area, i, title, body, children, tone }: { area: string; i: number; title: ReactNode; body?: ReactNode; children?: ReactNode; tone?: 'warm' }) {
  return (
    <section className={`ft-cell ft-cell--${area}`} data-tone={tone} style={{ ['--d' as string]: `${i * STEP}ms` }}>
      <p className="ft-copy">
        <b>{title}</b> {body}
      </p>
      {children}
    </section>
  )
}

/* ---------- Local: the diagram ---------- */

function Node({ icon, label }: { icon: ReactNode; label: string }) {
  return (
    <div className="ft-node">
      <span className="ft-node__icon">{icon}</span>
      <span className="ft-node__label">{label}</span>
    </div>
  )
}

function Local() {
  return (
    <div className="ft-pic ft-local" aria-hidden>
      <div className="ft-lan">
        <span className="ft-lan__label">Your network</span>
        <Node icon={<Smartphone size={22} />} label="iPhone" />
        <span className="ft-wire">
          <i />
        </span>
        <Node icon={<Cpu size={22} />} label="Pod hub" />
        <span className="ft-wire ft-wire--late">
          <i />
        </span>
        <Node icon={<BedDouble size={22} />} label="Bed" />
      </div>
      <span className="ft-cut">
        <span className="ft-cut__x">×</span>
      </span>
      <div className="ft-cloud">
        <Node icon={<CloudOff size={22} />} label="Cloud" />
      </div>
    </div>
  )
}

/* ---------- Paired: the QR code ---------- */

// A QR-shaped pattern: three finder squares and timing rows, the rest from a
// fixed seed so it never changes between renders. Illustrative, not scannable.
const QR = (() => {
  const n = 25
  let seed = 7
  const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647)
  const cells: [number, number][] = []
  const finder = (x: number, y: number) => x < 7 && y < 7
  const inFinder = (x: number, y: number) => finder(x, y) || finder(n - 1 - x, y) || finder(x, n - 1 - y)
  const nearFinder = (x: number, y: number) => (x < 8 && y < 8) || (x > n - 9 && y < 8) || (x < 8 && y > n - 9)
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      if (nearFinder(x, y) && !inFinder(x, y)) continue
      if (inFinder(x, y)) continue
      if (y === 6 || x === 6) {
        if ((x + y) % 2 === 0) cells.push([x, y])
        continue
      }
      if (rnd() < 0.48) cells.push([x, y])
    }
  return { n, cells }
})()

function Finder({ x, y }: { x: number; y: number }) {
  return (
    <>
      <rect x={x + 0.5} y={y + 0.5} width={6} height={6} rx={1.4} fill="none" stroke="currentColor" strokeWidth={1} />
      <rect x={x + 2} y={y + 2} width={3} height={3} rx={0.8} />
    </>
  )
}

function Paired() {
  const { n, cells } = QR
  return (
    <div className="ft-pic ft-paired" aria-hidden>
      <div className="ft-qr">
        <svg viewBox={`0 0 ${n} ${n}`} fill="currentColor">
          <Finder x={0} y={0} />
          <Finder x={n - 7} y={0} />
          <Finder x={0} y={n - 7} />
          {cells.map(([x, y]) => (
            <rect key={`${x}-${y}`} x={x + 0.08} y={y + 0.08} width={0.84} height={0.84} rx={0.22} />
          ))}
        </svg>
      </div>
      <span className="ft-pin">
        <Lock size={13} strokeWidth={2.4} /> Pinned
      </span>
    </div>
  )
}

/* ---------- Small: the stat ---------- */

function Small({ seen }: { seen: boolean }) {
  return (
    <div className="ft-pic ft-small">
      <span className="ft-stat">
        <Count value={seen ? 4.6 : 0} format={(v) => `${v.toFixed(1)} MB`} duration={900} />
      </span>
      <span className="ft-stat__label">bedussi-hub, the whole program</span>
    </div>
  )
}

/* ---------- Works: the list ---------- */

const DONE = ['Temperature per side', 'On, off and priming', 'Profiles on the hub', 'Vibration alarms', 'iPhone app, live', 'Shadow mode']
const NEXT = ['Base', 'Speaker', 'Nightly metrics', 'Signed releases', 'Home Assistant']

function Works() {
  return (
    <div className="ft-pic ft-works">
      <ul className="ft-chips" aria-label="Works today">
        {DONE.map((d, i) => (
          <li key={d} className="ft-chip" style={{ ['--k' as string]: i }}>
            <span className="ft-chip__tick">
              <Check size={12} strokeWidth={3} />
            </span>
            {d}
          </li>
        ))}
      </ul>
      <ul className="ft-chips ft-chips--next" aria-label="Coming in v1">
        <li className="ft-next">v1</li>
        {NEXT.map((d) => (
          <li key={d} className="ft-chip ft-chip--next">
            {d}
          </li>
        ))}
      </ul>
    </div>
  )
}

/* ---------- Stop: restore.sh ---------- */

function Stop() {
  return (
    <div className="ft-pic ft-stop" aria-hidden>
      <div className="ft-sh">
        <div>
          <span className="ft-sh__p">$</span> tools/hub/restore.sh
        </div>
        <div className="ft-sh__out">Eight Sleep is in control again: frank connected to dac after 3s</div>
      </div>
    </div>
  )
}

export default function Features() {
  const [ref, seen] = useSeen<HTMLDivElement>()
  return (
    <div className="ft" ref={ref} data-seen={seen || undefined}>
      <div className="ft-grid">
        <Tile area="local" i={0} title="Stays on your network." body="The hub runs the bed and keeps its data. Nothing goes to a cloud.">
          <Local />
        </Tile>
        <Tile area="paired" i={1} title="Paired, not open." body="Phones pair by QR code, and every request is pinned to the hub’s certificate.">
          <Paired />
        </Tile>
        <Tile area="small" i={2} title="Small." body="One Rust program, instead of several runtimes.">
          <Small seen={seen} />
        </Tile>
        <Tile area="works" i={3} title="What works today." body="On a real bed now, with more coming in v1.">
          <Works />
        </Tile>
        <Tile area="stop" i={4} title="Safe to stop." body="If Bedussi stops, the bed keeps its state. One script gives it back.">
          <Stop />
        </Tile>
        <Tile
          area="warn"
          i={5}
          tone="warm"
          title="Before you start."
          body="Bedussi needs root on the hub: opening it and using its serial console, which likely voids your warranty. It is built for one bed (a Pod 4 hub with a Pod 5 Base) and comes with no support. To undo it, reset the firmware and set the Pod up again in the Eight Sleep app."
        >
          <a href={REPO} className="ft-link">
            Read the code on GitHub →
          </a>
        </Tile>
      </div>
    </div>
  )
}
