import { ArrowRight, ArrowUpRight, CloudOff, UserRoundMinus, CreditCard, CodeXml } from 'lucide-react'
import Features from './Features'
import Hero from './Hero'
import Platforms from './Platforms'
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

export default function Page() {
  return (
    <div className="pg">
      <header className="pg-nav wrap">
        <a href="./" className="pg-brand" aria-label="Bedussi home">
          <img src={wordmark} alt="bedussi" height={22} />
        </a>
        <nav aria-label="Main">
          <a href="#features">Features</a>
          <a href="#apps">Apps</a>
          <a href="#setup">Setup</a>
          <a href={DOCS}>Docs <ArrowUpRight size={16} /></a>
        </nav>
        <a href={REPO} className="button outline"><GitHubMark /> GitHub</a>
      </header>

      <main>
        <section className="hero wrap">
          <div>
            <h1>Your bed.<br /><span>Your rules.</span></h1>
            <p>Run your Eight Sleep Pod on your own network. Set each side’s temperature, nightly routine and alarms with Bedussi.</p>
            <div className="actions">
              <a className="button" href="#setup">Get started <ArrowRight size={20} /></a>
              <a className="text-link" href={DOCS}>Read the docs <ArrowUpRight size={18} /></a>
            </div>
          </div>
          <Hero />
        </section>
        <div className="strip">
          <ul className="wrap">
            <li><CloudOff /> No cloud</li>
            <li><UserRoundMinus /> No account</li>
            <li><CreditCard /> No subscription</li>
            <li><CodeXml /> Open source</li>
          </ul>
        </div>
        <Features />
        <Platforms />
        <section id="setup" className="wrap setup">
          <div>
            <h2>Before you start</h2>
            <p>Bedussi runs on a Pod 4 hub with a Pod 5 Base. It needs root access through the hub’s serial console. Opening the hub likely voids your warranty.</p>
            <p>This is an independent project with no official support.</p>
            <a className="button" href="/docs/install/">Installation guide <ArrowUpRight size={20} /></a>
          </div>
          <div>
            <details>
              <summary>How does my phone connect?</summary>
              <p>Scan a QR code to pair your phone. The app pins the hub’s certificate and encrypts every request on your home network.</p>
            </details>
            <details>
              <summary>Where does my data go?</summary>
              <p>One small Rust program runs the bed and stores data on the hub. Bedussi sends no telemetry. An optional Docker logger saves sensor data beyond the hub’s 30-day window.</p>
            </details>
            <details>
              <summary>What else can the hub do?</summary>
              <p>Turn each side on or off, prime the Pod and install signed updates. Shadow mode lets you observe the bed before Bedussi takes control.</p>
            </details>
            <details>
              <summary>Can I switch back to Eight Sleep?</summary>
              <p>If Bedussi stops, the bed keeps its last state. To return to Eight Sleep, run the restore script, reset the firmware and set up the Pod again in the Eight Sleep app.</p>
            </details>
          </div>
        </section>
      </main>

      <footer className="pg-foot wrap">
        <p>
          Bedussi builds on the protocol work and root method of{' '}
          <a href="https://github.com/throwaway31265/free-sleep">free-sleep</a>. It is an independent project, not affiliated
          with or endorsed by Eight Sleep. Eight Sleep and Pod are trademarks of their owner. MIT licensed.
        </p>
        <a href={REPO} className="text-link">
          <GitHubMark /> Source on GitHub
        </a>
      </footer>
    </div>
  )
}
