import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  AlarmClock, BatteryLow, BedDouble, Check, CircleX, Moon, RotateCcw,
  ShieldCheck, Smartphone, TriangleAlert,
} from 'lucide-react'
import { Count, useReducedMotion } from './kit'
import mark from './assets/mark.svg'
import './features.css'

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

function Tile({ area, title, body, children }: {
  area: string
  title: string
  body: string
  children: ReactNode
}) {
  const [ref, seen] = useSeen<HTMLElement>()
  return (
    <article className={`ft-tile ft-${area}`} id={area === 'wear' ? 'emmc' : undefined} ref={ref} data-seen={seen || undefined}>
      <div className="ft-copy">
        <h3>{title}</h3>
        <p>{body}</p>
      </div>
      {children}
    </article>
  )
}

function Overnight() {
  return (
    <ol className="ft-timeline" aria-label="Example night">
      <li><BatteryLow /><time dateTime="01:12">1:12 AM</time>Phone dies</li>
      <li><Moon /><time dateTime="03:00">3:00 AM</time>Bed cools</li>
      <li><AlarmClock /><time dateTime="06:30">6:30 AM</time>Bed vibrates</li>
    </ol>
  )
}

function Controller() {
  const [ref, seen] = useSeen<HTMLDivElement>()
  return (
    <div className="ft-circuit" ref={ref}>
      <div className="ft-chip">
        <div className="ft-chip-face">
          <Count value={seen ? 4.6 : 0} format={(n) => `${n.toFixed(1)} MB`} duration={900} aria-label="4.6 MB" />
          <span>bedussi-hub</span>
        </div>
      </div>
    </div>
  )
}

function Pairing() {
  const [paired, setPaired] = useState(true)
  return (
    <div className="ft-phones" role="group" aria-label="Pairing demo">
      <div>
        <Smartphone aria-hidden />
        <span>My iPhone</span>
        <span className="ft-verified"><Check size={15} /> Paired</span>
      </div>
      <div data-revoked={!paired}>
        <Smartphone aria-hidden />
        <span aria-live="polite">Guest phone{!paired && <small>Access revoked</small>}</span>
        <button type="button" onClick={() => setPaired(!paired)} aria-label={paired ? 'Revoke guest phone access in demo' : 'Pair guest phone again in demo'}>
          {paired ? 'Revoke' : 'Pair again'}
        </button>
      </div>
    </div>
  )
}

function Network() {
  return (
    <div className="ft-network" aria-hidden>
      <span><Smartphone /></span>
      <i />
      <img src={mark} width={78} height={78} alt="" />
      <i />
      <span><BedDouble /></span>
    </div>
  )
}

const readings = [
  { state: 'Good', wear: '20–30%', detail: 'Spare blocks normal', writes: '354 MB' },
  { state: 'Aging', wear: '80–90%', detail: 'Spare blocks running low', writes: '412 MB' },
  { state: 'Worn', wear: '100%+', detail: 'Spare blocks nearly gone', writes: '268 MB' },
]

function Storage() {
  const [reading, setReading] = useState(readings[0])
  return (
    <figure className="ft-meter" data-health={reading.state}>
      <div className="ft-gauge">
        <div className="ft-needle" />
        <strong aria-live="polite">{reading.wear}</strong>
        <span>rated life used</span>
      </div>
      <figcaption>
        <div className="ft-samples" role="group" aria-label="Example eMMC readings">
          {readings.map(sample => (
            <button key={sample.state} type="button" aria-pressed={reading === sample} onClick={() => setReading(sample)}>
              {sample.state}
            </button>
          ))}
        </div>
        <div aria-live="polite">
          <b>{reading.detail}</b>
          <span>Example · {reading.writes} written per day</span>
        </div>
      </figcaption>
    </figure>
  )
}

function Rollback() {
  return (
    <>
      <div className="ft-rollback" aria-hidden>
        <div><CircleX /> Update failed</div>
        <RotateCcw />
        <div><ShieldCheck /> Restored</div>
      </div>
      <a href="/docs/releases/#on-the-hub-switch-confirm-roll-back">How rollback works →</a>
    </>
  )
}

function Hub() {
  return (
    <section className="ft" id="hub">
      <h2>Inside the hub.</h2>
      <p className="ft-intro">
        Bedussi limits the temperature settings it sends to the Pod. Eight Sleep’s own controller still runs the
        pumps, heaters and sensors.
      </p>
      <div className="ft-grid">
        <Tile area="night" title="Dead phone? Your alarm still works."
          body="Your Pod runs the night on its own, from the first cooldown to your morning vibration alarm.">
          <Overnight />
        </Tile>
        <Tile area="small" title="No extra server."
          body="Bedussi runs on the Pod itself. Once you’re set up, you can shut your computer down.">
          <Controller />
        </Tile>
        <Tile area="paired" title="You decide who has access."
          body="Pair each phone with a one-time QR code. Remove one without reconnecting the others.">
          <Pairing />
        </Tile>
        <Tile area="local" title="Internet down? Sleep as usual."
          body="Your routines keep running offline. Your data stays at home. Bedussi sends no telemetry.">
          <Network />
        </Tile>
        <Tile area="wear" title="Is your hub wearing out?"
          body="Check how much life your Pod’s storage chip (eMMC) has used. Supported hubs also show daily writes and warn you when spare blocks run low.">
          <Storage />
        </Tile>
        <Tile area="updates" title="Bad update? It rolls back."
          body="The hub checks each release signature. If an update fails to start within 90 seconds, the hub restores the previous version.">
          <Rollback />
        </Tile>
      </div>
    </section>
  )
}

function Setup() {
  return (
    <section className="ft-setup">
      <h2><TriangleAlert aria-hidden /> Before you start</h2>
      <div>
        <p>Bedussi is built for a Pod 4 hub with a Pod 5 Base. Root access requires opening the hub and using its serial console, which likely voids your warranty. Incorrect wiring can permanently damage the hub. Bedussi comes without support.</p>
        <a href="/docs/install/">Installation guide →</a>
      </div>
    </section>
  )
}

export default function Features() {
  return (
    <>
      <Hub />
      <Setup />
      <Recovery />
    </>
  )
}
