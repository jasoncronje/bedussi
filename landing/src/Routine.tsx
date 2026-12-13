import { AlarmClock, AudioLines, BedDouble, Moon, Sunrise, Sunset } from 'lucide-react'
import './routine.css'

// What Bedussi does through the night, in the same ruled bento as the
// platforms and features sections: the routine across the top, three
// smaller features below.
export default function Routine() {
  return (
    <section className="rt" id="features">
      <header className="pf-head">
        <h2>From bedtime to wake‑up.</h2>
      </header>
      <div className="rt-grid">
        <div className="rt-cell rt-cell--night">
          <p className="rt-copy">
            <b>A routine for each side.</b> Pick a level for bedtime, night and dawn. The hub runs both profiles, even
            when your phone is off.
          </p>
          <div className="rt-schedule" aria-label="Example night profile">
            <div>
              <Sunset size={20} /> Bedtime <b data-tone="cool">−1</b>
            </div>
            <div>
              <Moon size={20} /> Night <b data-tone="cool">−4</b>
            </div>
            <div>
              <Sunrise size={20} /> Dawn <b data-tone="warm">+2</b>
            </div>
          </div>
        </div>
        <article className="rt-cell">
          <AlarmClock size={22} className="rt-icon" />
          <p className="rt-copy">
            <b>Quiet alarms.</b> Set a vibration alarm on your side and let the other side sleep in.
          </p>
        </article>
        <article className="rt-cell">
          <BedDouble size={22} className="rt-icon" />
          <p className="rt-copy">
            <b>Base controls.</b> Adjust the Base or switch to a saved position for reading or sleep.
          </p>
        </article>
        <article className="rt-cell">
          <AudioLines size={22} className="rt-icon" />
          <p className="rt-copy">
            <b>Sleep sounds.</b> Choose a soundscape and set the speaker volume from bed.
          </p>
        </article>
      </div>
    </section>
  )
}
