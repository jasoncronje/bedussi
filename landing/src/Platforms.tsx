import './platforms.css'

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
              <i key={k} style={{ ['--h' as string]: `${h}%` }} />
            ))}
          </div>
        </div>
      </div>
    </div>
  )
}

export default function Platforms() {
  return (
    <section className="apps" id="apps">
      <div className="wrap">
        <h2>One hub, three apps.</h2>
        <div className="devices">
          <article>
            <h3>iPhone</h3>
            <p>Watch the bed respond in real time in the native SwiftUI app, in light or dark mode.</p>
            <Phone os="ios" level="−3" side="Left · Night" />
          </article>
          <article>
            <h3>Android</h3>
            <p>Change profiles and alarms, adjust the Base and review nightly metrics.</p>
            <Phone os="android" level="+2" side="Right · Bedtime" />
          </article>
          <article>
            <h3>Web</h3>
            <p>Control the bed and see nightly charts in a browser. The hub token stays on the server.</p>
            <Browser />
          </article>
        </div>
        <p>Automate your bed with <a href="/docs/home-assistant/">Home Assistant</a>, MQTT, the <a href="/docs/api/">HTTPS API</a> or the MCP server.</p>
      </div>
    </section>
  )
}
