import { AlarmClock, AudioLines, BedDouble, Moon, Sunrise, Sunset } from 'lucide-react'
import './features.css'

export default function Features() {
  return (
    <section className="wrap features" id="features">
      <h2>From bedtime to wake-up.</h2>
      <div className="night">
        <div>
          <h3>A routine for each side</h3>
          <p>Pick a level for bedtime, night and dawn. The hub runs both profiles, even when your phone is off.</p>
        </div>
        <div className="schedule" aria-label="Example night profile">
          <div><Sunset /> Bedtime <b>−1</b></div>
          <div><Moon /> Night <b>−4</b></div>
          <div><Sunrise /> Dawn <b>+2</b></div>
        </div>
      </div>
      <div className="extras">
        <article>
          <AlarmClock />
          <h3>Quiet alarms</h3>
          <p>Set a vibration alarm on your side and let the other side sleep in.</p>
        </article>
        <article>
          <BedDouble />
          <h3>Base controls</h3>
          <p>Adjust the Base or switch to a saved position for reading or sleep.</p>
        </article>
        <article>
          <AudioLines />
          <h3>Sleep sounds</h3>
          <p>Choose a soundscape and set the speaker volume from bed.</p>
        </article>
      </div>
    </section>
  )
}
