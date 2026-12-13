import { AlarmClock, AudioLines, BedDouble, Moon, Sunrise, Sunset } from 'lucide-react'
import { useSeen } from './Features'
import './routine.css'

// The three points sit at the centers of the label columns. Keep the text
// outside the chart so it stays readable as the curve changes aspect ratio.
const curve = 'M0 50 H150 C260 50 340 75 450 75 S630 25 750 25 H900'

function NightProfile() {
  const [ref, seen] = useSeen<HTMLDivElement>()
  return (
    <div className="rt-profile" ref={ref} data-seen={seen || undefined}>
      <svg viewBox="0 0 900 100" preserveAspectRatio="none" aria-hidden>
        <defs>
          <linearGradient id="night-levels">
            <stop stopColor="#99c9ff" />
            <stop offset="50%" stopColor="#618aff" />
            <stop offset="70%" stopColor="#bcadff" />
            <stop offset="86%" stopColor="#ffae75" />
          </linearGradient>
        </defs>
        <path className="rt-area" d={curve + ' V100 H0 Z'} fill="url(#night-levels)" />
        <path d={curve} fill="none" stroke="url(#night-levels)" strokeWidth="3" vectorEffect="non-scaling-stroke" />
      </svg>
      <ol aria-label="Example night profile">
        <li><Sunset aria-hidden /> Bedtime <strong>−1</strong></li>
        <li><Moon aria-hidden /> Night <strong>−4</strong></li>
        <li><Sunrise aria-hidden /> Dawn <strong>+2</strong></li>
      </ol>
    </div>
  )
}

export default function Routine() {
  return (
    <section className="rt" id="features">
      <header>
        <h2>From bedtime to wake‑up.</h2>
        <p>Pick a level for bedtime, night and dawn on each side. The hub runs both profiles, even when your phone is off.</p>
      </header>
      <NightProfile />
      <div className="rt-details">
        <article>
          <AlarmClock aria-hidden />
          <h3>Quiet alarms</h3>
          <p>Set a vibration alarm on your side and let the other side sleep in.</p>
        </article>
        <article>
          <BedDouble aria-hidden />
          <h3>Base controls</h3>
          <p>Adjust the Base or switch to a saved position for reading or sleep.</p>
        </article>
        <article>
          <AudioLines aria-hidden />
          <h3>Sleep sounds</h3>
          <p>Choose a soundscape and set the speaker volume from bed.</p>
        </article>
      </div>
    </section>
  )
}
