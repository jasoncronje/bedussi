import { useEffect } from 'react'
import Features from './Features'
import Hero from './Hero'
import Platforms from './Platforms'
import Routine from './Routine'
import { ArrowRight, CloudOff, CodeXml, CreditCard, UserRoundMinus } from 'lucide-react'
import wordmark from './assets/wordmark.svg'

const REPO = 'https://github.com/jasoncronje/bedussi'
const DOCS = '/docs/'
const INSTALL = '/docs/install/'

const FAQ = [
  ['How does my phone connect?', 'Scan a QR code to pair your phone. The app pins the hub’s certificate and encrypts every request on your home network.'],
  ['Where does my data go?', 'One small Rust program runs the bed and stores data on the hub. Bedussi sends no telemetry. An optional Docker logger saves sensor data beyond the hub’s 30-day window.'],
  ['What happens if Bedussi stops?', 'In a Pod 4 test, we disconnected the control software for 90 seconds. The active side kept cooling at its set level, and its timer kept counting down. The Pod reconnected when Eight Sleep’s software restarted.'],
  ['What does a factory firmware reset undo?', 'On Pod 4, a firmware reset restores Eight Sleep’s software and removes the password and SSH changes used for root access. Set up the Pod again in the Eight Sleep app. A firmware update can leave Bedussi files on the card.'],
]

function GitHubMark() {
  return (
    <svg width="18" height="18" viewBox="0 0 16 16" aria-hidden fill="currentColor">
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
    </svg>
  )
}

export default function Page() {
  // The browser can look for a fragment before React mounts the sections.
  useEffect(() => {
    const id = window.location.hash.slice(1)
    if (id) document.getElementById(id)?.scrollIntoView()
  }, [])

  return (
    <div className="pg">
      <header className="pg-nav">
        <a href="./" className="pg-brand" aria-label="Bedussi home">
          <img src={wordmark} alt="bedussi" height={22} />
        </a>
        <nav>
          <a href="#features">Features</a>
          <a href="#recovery">Recovery</a>
          <a href="#faq">FAQ</a>
          <a href={DOCS}>Docs</a>
          <a href={REPO} className="pg-gh">
            <GitHubMark /> GitHub
          </a>
        </nav>
      </header>

      <main>
        <section className="pg-hero">
          <div className="pg-intro">
            <h1>
              Your bed. <span>Your rules.</span>
            </h1>
            <p className="pg-lede">
              Run your Eight Sleep Pod on your own network. Set each side’s temperature, nightly routine and alarms with
              Bedussi, from iPhone, Android or the web.
            </p>
            <div className="pg-ctas">
              <a className="pg-btn pg-btn--primary" href={INSTALL}>
                Get started <ArrowRight size={17} aria-hidden />
              </a>
              <a className="pg-btn" href={DOCS}>
                Read the docs
              </a>
            </div>
          </div>
          <figure className="pg-demo">
            <Hero />
            <figcaption>Try − or + to see the command in the hub log.</figcaption>
          </figure>
          <ul className="pg-badges">
            <li>
              <CloudOff size={16} /> No cloud
            </li>
            <li>
              <UserRoundMinus size={16} /> No account
            </li>
            <li>
              <CreditCard size={16} /> No subscription
            </li>
            <li>
              <CodeXml size={16} /> Open source
            </li>
          </ul>
        </section>

        <Routine />

        <Platforms />

        <Features />

        <section className="pg-faq" id="faq">
          <h2>Questions</h2>
          <div>
            {FAQ.map(([q, a]) => (
              <details key={q}>
                <summary>{q}</summary>
                <p>{a}</p>
              </details>
            ))}
          </div>
        </section>
      </main>

      <footer className="pg-foot">
        <p>
          Bedussi builds on the protocol work and root method of{' '}
          <a href="https://github.com/throwaway31265/free-sleep">free-sleep</a>. It is an independent project, not affiliated
          with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner. MIT licensed.
        </p>
        <a href={REPO} className="pg-gh">
          <GitHubMark /> Source on GitHub
        </a>
      </footer>
    </div>
  )
}
