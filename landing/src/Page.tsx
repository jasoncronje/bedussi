import Hero from './Hero'
import wordmark from './assets/wordmark.svg'

const REPO = 'https://github.com/jasoncronje/bedussi'
const DOCS = '/docs/'

function GitHubMark() {
  return (
    <svg width="18" height="18" viewBox="0 0 16 16" aria-hidden fill="currentColor">
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
    </svg>
  )
}

const POINTS = [
  { title: 'Local', body: 'The hub runs the bed and keeps its data. Bedussi sends nothing off your network.' },
  { title: 'Paired, not open', body: 'Phones pair by QR code. Every request is encrypted and pinned to the hub’s certificate.' },
  { title: 'Small', body: 'One Rust program on the hub, instead of several runtimes.' },
  { title: 'Safe to stop', body: 'If Bedussi stops, the bed keeps its state. Eight Sleep’s software goes back with one script.' },
]

const WORKS = [
  'Temperature per side, from −10 to +10, with on, off and priming.',
  'Profiles that run the night on the hub: bedtime, night and dawn for each side.',
  'Vibration alarms on the hub.',
  'The iPhone app, paired with the hub and following it live.',
  'Shadow mode, where Eight Sleep’s software still runs the bed and Bedussi only watches.',
]

export default function Page() {
  return (
    <div className="pg">
      <header className="pg-nav">
        <a href="./" className="pg-brand" aria-label="Bedussi home">
          <img src={wordmark} alt="bedussi" height={22} />
        </a>
        <nav>
          <a href={DOCS}>Docs</a>
          <a href={REPO} className="pg-gh">
            <GitHubMark /> GitHub
          </a>
        </nav>
      </header>

      <main>
        <section className="pg-hero">
          <h1>Sleep on your own network.</h1>
          <p className="pg-lede">
            Local control for the Eight Sleep Pod. Bedussi puts one small program on the Pod’s own hub and pairs it with a
            native iPhone app. No cloud, no account, no subscription.
          </p>
          <div className="pg-ctas">
            <a className="pg-btn pg-btn--primary" href={REPO}>
              <GitHubMark /> View on GitHub
            </a>
            <a className="pg-btn" href={DOCS}>
              Read the docs
            </a>
          </div>
        </section>

        <div className="pg-demo">
          <Hero />
          <p className="pg-try">Press − or + on the phone to send a command and watch the hub log it.</p>
        </div>

        <section className="pg-points">
          {POINTS.map((p) => (
            <div key={p.title} className="pg-point">
              <h3>{p.title}</h3>
              <p>{p.body}</p>
            </div>
          ))}
        </section>

        <section className="pg-split">
          <div>
            <h2>What works today</h2>
            <ul>
              {WORKS.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
            <p className="pg-muted">
              Coming in v1: Base and speaker control, nightly metrics, signed releases and Home Assistant.
            </p>
          </div>
          <aside className="pg-warn">
            <h2>Before you start</h2>
            <p>
              Bedussi needs root on the hub, which means opening it and using its serial console. That likely voids your
              warranty. It is built for one bed (a Pod 4 hub with a Pod 5 Base) and comes with no support.
            </p>
            <p>To undo it, reset the firmware and set the Pod up again in the Eight Sleep app.</p>
            <a href={REPO} className="pg-link">
              Read the code on GitHub →
            </a>
          </aside>
        </section>
      </main>

      <footer className="pg-foot">
        <p>
          Bedussi builds on the protocol work and root method of{' '}
          <a href="https://github.com/throwaway31265/free-sleep">free-sleep</a>. It is an independent project, not affiliated
          with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner. MIT licensed.
        </p>
        <a href={REPO} className="pg-gh">
          <GitHubMark /> jasoncronje/bedussi
        </a>
      </footer>
    </div>
  )
}
