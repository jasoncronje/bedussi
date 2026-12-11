import type { ReactNode } from 'react'
import { useSeen } from './Features'
import './platforms.css'

// Where Bedussi runs: five ways into the same hub, in the features bento's
// ruled style. Two phones and a browser on top, the two for tinkerers below.
//
//   Tile      Span (of 6)  The one thing                               Moves
//   iPhone    2            a native screen: sky, level, glass keys     the level settles on
//   Android   2            the same bed on Android                      the level settles on
//   Web       2            a browser with the sidebar and a night       the night's bars grow
//   Docker    3            compose up, then the logger's /health        the output prints
//   API/MCP   3            an assistant asks, the MCP tool acts         the tool line prints

const STEP = 110

function Tile({ area, i, kicker, title, body, children }: { area: string; i: number; kicker: string; title: ReactNode; body: ReactNode; children: ReactNode }) {
  return (
    <section className={`pf-cell pf-cell--${area}`} style={{ ['--d' as string]: `${i * STEP}ms` }}>
      <span className="pf-kicker">{kicker}</span>
      <p className="pf-copy">
        <b>{title}</b> {body}
      </p>
      <div className="pf-pic">{children}</div>
    </section>
  )
}

function Phone({ os, level, side }: { os: 'ios' | 'android'; level: string; side: string }) {
  return (
    <div className={`pf-phone pf-phone--${os}`} aria-hidden>
      <span className="pf-phone__cam" />
      <span className="pf-phone__side">{side}</span>
      <span className="pf-phone__level">{level}</span>
      <span className="pf-phone__keys">
        <i>−</i>
        <i>+</i>
      </span>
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
    <div className="pf-sh" aria-hidden>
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

export default function Platforms() {
  const [ref, seen] = useSeen<HTMLDivElement>()
  return (
    <div className="pf" ref={ref} data-seen={seen || undefined}>
      <header className="pf-head">
        <h2>One hub. Every way in.</h2>
        <p>Every app pairs with the hub and talks to it over your own network. Pick the one in your hand.</p>
      </header>
      <div className="pf-grid">
        <Tile area="ios" i={0} kicker="iPhone" title="Native, not wrapped." body="A SwiftUI app that follows the bed live, in light and dark, and on the unfolded Duo display.">
          <Phone os="ios" level="−3" side="Left · Night" />
        </Tile>
        <Tile area="android" i={1} kicker="Android" title="The same bed on Android." body="Profiles, alarms, the Base and your nights, pinned to the hub like the iPhone app.">
          <Phone os="android" level="+2" side="Right · Bedtime" />
        </Tile>
        <Tile area="web" i={2} kicker="Web" title="From any browser." body="Charts for every night and control behind one password. The hub’s token never reaches the browser.">
          <Browser />
        </Tile>
        <Tile
          area="docker"
          i={3}
          kicker="Docker"
          title="Record every night."
          body="A small container on an always-on machine keeps every sensor message, archives what the hub prunes after 30 days, and serves the web app."
        >
          <Shell
            lines={[
              { cmd: 'docker compose up -d' },
              { cmd: 'curl -s :8080/health' },
              { out: '200 · lastRecordAgeSeconds 1 · problems []' },
            ]}
          />
        </Tile>
        <Tile
          area="api"
          i={4}
          kicker="API · MCP"
          title="Build on it."
          body="A documented HTTPS API, MQTT, a Home Assistant integration, and an MCP server so an assistant like Claude can run the bed when you ask."
        >
          <Shell
            lines={[
              { cmd: 'claude mcp add bedussi -- bedussi-mcp' },
              { ask: 'Make my side a little cooler tonight.' },
              { out: 'set_side_temperature · left · −20 · done' },
            ]}
          />
        </Tile>
      </div>
    </div>
  )
}
