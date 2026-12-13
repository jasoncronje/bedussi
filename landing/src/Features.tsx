import { useEffect, useRef, useState, type ReactNode } from 'react'
import { BedDouble, Check, CloudOff, Cpu, Lock, Smartphone } from 'lucide-react'
import { Count, useReducedMotion } from './kit'
import './features.css'

// The features section as a ruled bento: one rounded container, 1px rules,
// mixed spans.
//
//   Tile      Span   Kind        The one thing                          Moves
//   Local     2 × 1  Diagram     phone, hub and Pod inside your network  a packet runs phone → hub → Pod
//   Paired    1 × 1  Object      the pairing QR code and its pin         the pin badge settles on
//   Small     1 × 1  Stat        the hub program's size                  the number counts up
//   Works     2 × 1  Component   what works today, and what's next      the ticks land in order
//   Flash     3 × 1  Gauge       an example from the demo hub
//   Updates   1 × 1  Link        signed updates and automatic rollback
//   Before    2 × 1  Statement   the warning, in the warm color          holds still
//
// Each tile plays its one beat once, as the grid scrolls in, 110ms after
// the one before it in reading order.

const STEP = 110

export function useSeen<T extends Element>() {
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
      { threshold: 0.1 },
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

const DONE = ['Temperature per side', 'On, off and priming', 'Profiles on the hub', 'Vibration alarms', 'Base and presets', 'Speaker and soundscapes', 'Nightly metrics', 'Signed updates', 'Home Assistant', 'Shadow mode']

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
    </div>
  )
}

function Recovery() {
  const [ref, seen] = useSeen<HTMLElement>()
  return (
    <section className="ft-recovery" id="recovery" ref={ref} data-seen={seen || undefined}>
      <div>
        <h2>Switch back to Eight Sleep.</h2>
        <p>
          Bedussi starts in shadow mode on a fresh install. Watch live readings while Eight Sleep runs the bed.
          After you take control, one command hands it back without a firmware reset.
        </p>
        <div className="ft-sh">
          <code><span aria-hidden>$ </span>tools/hub/restore.sh</code>
          <div className="ft-sh__out" aria-hidden>Eight Sleep is in control again: frank connected to dac after 3s</div>
        </div>
        <a href="/docs/install/#undo">Restore control or remove Bedussi →</a>
      </div>
      <div>
        <h3>Back to stock firmware</h3>
        <p>
          An Eight Sleep firmware update restores the stock software. Bedussi stops running, but its folder stays on
          the card. To return to factory firmware, re-enable updates, reset the firmware and set up the Pod again in
          the Eight Sleep app.
        </p>
        <a href="/docs/runbooks/root-pod4/#15-go-back-to-stock">Follow the Pod 4 reset guide →</a>
        <h3>Coming from Free Sleep?</h3>
        <p>
          On Pod 4, use the migration script to preview your schedules and alarms before importing them.
          It keeps Free Sleep’s files so you can switch back.
        </p>
        <a href="/docs/migrating-from-free-sleep/">Free Sleep migration guide →</a>
      </div>
    </section>
  )
}

function Hub() {
  const [ref, seen] = useSeen<HTMLElement>()
  return (
    <section className="ft" id="hub" ref={ref} data-seen={seen || undefined}>
      <h2>Inside the hub.</h2>
      <p className="ft-intro">
        Bedussi limits the temperature settings it sends to the Pod. Eight Sleep’s own controller still runs the
        pumps, heaters and sensors.
      </p>
      <div className="ft-grid">
        <Tile area="local" i={0} title="Your nights stay local." body="The hub runs your routines offline and stores your data at home. Bedussi sends no telemetry.">
          <Local />
        </Tile>
        <Tile area="paired" i={1} title="One code per phone." body="Pair with a single-use QR code. You can revoke each phone’s access separately.">
          <Paired />
        </Tile>
        <Tile area="small" i={2} title="One Rust program." body="It runs right on the Pod.">
          <Small seen={seen} />
        </Tile>
        <Tile area="works" i={3} title="What runs on the hub.">
          <Works />
        </Tile>
        <Tile
          area="flash"
          i={4}
          title="eMMC health."
          body="On supported hubs, see storage chip wear, estimated daily writes and warnings when spare blocks run low."
        >
          <figure className="ft-flash" id="emmc">
            <figcaption>Hub → Flash · Example</figcaption>
            <strong>20–30% of rated life used</strong>
            <span>Spare blocks normal · 354 MB a day</span>
          </figure>
        </Tile>
        <Tile
          area="updates"
          i={5}
          title="Signed updates."
          body="The hub checks each release signature. If an update fails to start within 90 seconds, the hub restores the previous version."
        >
          <a href="/docs/releases/#on-the-hub-switch-confirm-roll-back" className="ft-link">How rollback works →</a>
        </Tile>
        <Tile
          area="warn"
          i={6}
          tone="warm"
          title="Before you start."
          body="Bedussi is built for a Pod 4 hub with a Pod 5 Base. Root access requires opening the hub and using its serial console, which likely voids your warranty. Incorrect wiring can permanently damage the hub. Bedussi comes without support."
        >
          <a href="/docs/install/" className="ft-link">
            Installation guide →
          </a>
        </Tile>
      </div>
    </section>
  )
}

export default function Features() {
  return (
    <>
      <Hub />
      <Recovery />
    </>
  )
}
