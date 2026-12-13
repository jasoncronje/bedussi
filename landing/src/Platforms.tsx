import { useState, type KeyboardEvent } from 'react'
import { AlarmClock, Moon, Sunrise, Sunset } from 'lucide-react'
import { Phone, Stage } from './kit'
import { useSeen } from './Features'
import './platforms.css'

function Apps() {
  return (
    <Stage width={480} height={500} theme="dark" unframed>
      {() => (
        <>
          <Phone width={202} dark frame="pro" time="10:41" className="pf-ios" aria-hidden>
            <Side name="Left" level="−3" alarm="6:30 AM" />
          </Phone>
          <Phone width={198} dark frame="android" time="10:41" className="pf-android" aria-hidden>
            <Side name="Right" level="+2" alarm="7:15 AM" />
          </Phone>
        </>
      )}
    </Stage>
  )
}

function Side({ name, level, alarm }: { name: string; level: string; alarm: string }) {
  return (
    <div className="pf-side">
      <b>{name} side</b>
      <div className="pf-level"><span>−</span>{level}<span>+</span></div>
      <div className="pf-night">
        <span><Sunset />Bedtime<b>0</b></span>
        <span><Moon />Night<b>{level}</b></span>
        <span><Sunrise />Dawn<b>+2</b></span>
      </div>
      <div className="pf-alarm"><AlarmClock />{alarm}</div>
    </div>
  )
}

const BARS = [38, 52, 70, 64, 82, 76, 58, 66, 88, 72, 60, 44, 56, 68, 50, 34]

function Browser() {
  return (
    <div className="pf-browser" aria-hidden>
      <div className="pf-browser__bar">
        <i />
        <i />
        <i />
        <span>bedussi.home</span>
      </div>
      <div className="pf-browser__body">
        <div className="pf-browser__nav">
          <b />
          <span />
          <span />
          <span />
        </div>
        <div className="pf-browser__main">
          <span className="pf-browser__title">Last night</span>
          <div className="pf-bars">
            {BARS.map((h, k) => (
              <i key={k} style={{ ['--h' as string]: `${h}%`, ['--k' as string]: k }} />
            ))}
          </div>
        </div>
      </div>
    </div>
  )
}

function Shell({ lines }: { lines: { cmd?: string; out?: string; ask?: string }[] }) {
  return (
    <div className="pf-sh">
      {lines.map((l, k) => (
        <div key={k} className={l.out ? 'pf-sh__out' : l.ask ? 'pf-sh__ask' : undefined} style={{ ['--k' as string]: k }}>
          {l.cmd && (
            <>
              <span className="pf-sh__p">$</span> {l.cmd}
            </>
          )}
          {l.ask && (
            <>
              <span className="pf-sh__p">›</span> {l.ask}
            </>
          )}
          {l.out}
        </div>
      ))}
    </div>
  )
}

const platforms = [
  {
    name: 'Apps',
    copy: (
      <>
        <p><b>iPhone.</b> The native SwiftUI app follows the bed live, in light and dark modes and on the unfolded Duo display.</p>
        <p><b>Android.</b> Set profiles and alarms, adjust the Base and review your nights.</p>
      </>
    ),
    preview: <Apps />,
  },
  {
    name: 'Web',
    copy: <p><b>From any browser.</b> See charts for every night and control the bed behind one password. The hub’s token never reaches the browser.</p>,
    preview: <Browser />,
  },
  {
    name: 'Docker',
    copy: <p><b>Record every night.</b> A small container on an always-on machine keeps every sensor message, archives what the hub prunes after 30 days, and serves the web app.</p>,
    preview: (
      <Shell lines={[
        { cmd: 'docker compose up -d' },
        { cmd: 'curl -s :8080/health' },
        { out: '200 · lastRecordAgeSeconds 1 · problems []' },
      ]} />
    ),
  },
  {
    name: 'API · MCP',
    copy: <p><b>Build on it.</b> Use the HTTPS API, MQTT or Home Assistant. The MCP server lets an assistant like Claude run the bed when you ask.</p>,
    preview: (
      <Shell lines={[
        { cmd: 'claude mcp add bedussi -- bedussi-mcp' },
        { ask: 'Make my side a little cooler tonight.' },
        { out: 'set_side_temperature · left · −20 · done' },
      ]} />
    ),
  },
]

export default function Platforms() {
  const [ref, seen] = useSeen<HTMLElement>()
  const [active, setActive] = useState(0)

  function moveTab(event: KeyboardEvent<HTMLButtonElement>) {
    const count = platforms.length
    const destinations: Record<string, number> = {
      ArrowRight: (active + 1) % count,
      ArrowLeft: (active + count - 1) % count,
      Home: 0,
      End: count - 1,
    }
    const next = destinations[event.key]
    if (next === undefined) return
    event.preventDefault()
    setActive(next)
    document.getElementById(`pf-tab-${next}`)?.focus()
  }

  return (
    <section className="pf" ref={ref} data-seen={seen || undefined} aria-labelledby="pf-title">
      <div className="pf-intro">
        <h2 id="pf-title">One hub. Every way in.</h2>
        <p>Every app connects to the hub over your home network.</p>
        <div className="pf-tabs" role="tablist" aria-label="Platforms">
          {platforms.map(({ name }, i) => (
            <button
              type="button"
              role="tab"
              key={name}
              id={`pf-tab-${i}`}
              aria-selected={active === i}
              aria-controls={`pf-panel-${i}`}
              tabIndex={active === i ? 0 : -1}
              onClick={() => setActive(i)}
              onKeyDown={moveTab}
            >
              {name}
            </button>
          ))}
        </div>
      </div>
      {platforms.map(({ name, copy, preview }, i) => (
        <div
          key={name}
          className="pf-panel"
          id={`pf-panel-${i}`}
          role="tabpanel"
          aria-labelledby={`pf-tab-${i}`}
          tabIndex={active === i ? 0 : -1}
          aria-hidden={active !== i}
        >
          <div className="pf-copy">{copy}</div>
          {active === i && <div className="pf-pic">{preview}</div>}
        </div>
      ))}
    </section>
  )
}
