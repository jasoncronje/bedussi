import { useState } from 'react'
import { Minus, Plus, Snowflake, Sun, Thermometer } from 'lucide-react'
import './hero.css'

function TemperatureEffect({ level, x }: { level: number; x: number }) {
  if (!level) return null
  const cool = level < 0
  const lift = Math.abs(level) * 2
  return (
    <g transform={`translate(${x} ${42 - lift})`} stroke={cool ? '#2458ea' : '#e54e29'}>
      {[-1, 0, 1].map(i => (
        <g key={i} transform={`translate(${i * 58} ${i === 0 ? -12 : 6})`}>
          <g className="drift" style={{ animationDelay: `${i * 0.6 - 1.2}s` }}>
            {cool ? (
              <Snowflake x="-20" y="-20" size={40} stroke="inherit" strokeWidth={2.2} />
            ) : (
              <path d="M-4 17C-19 0 16-2 2-23" strokeWidth="7" />
            )}
          </g>
        </g>
      ))}
    </g>
  )
}

function Pillow({ right }: { right: boolean }) {
  return (
    <g transform={right ? 'translate(640 0) scale(-1 1)' : undefined}>
      <path fill="#e3e1f4" d="M110 211Q108 196 129 136L298 135L309 204Q311 226 289 227H132Q109 229 110 211Z" />
      <path fill="#fffefa" d="M112 192Q111 185 121 174L135 136Q126 113 158 121Q221 110 278 120Q303 110 299 138L307 185Q314 209 289 201Q222 210 135 201Q103 210 112 192Z" />
      <path d="M136 135l13 7M299 137l-10 8M132 201l13-12M288 201l-8-9" strokeWidth="3.5" />
      <path d="M163 133Q202 125 237 129" stroke="#e2def1" strokeWidth="7" />
    </g>
  )
}

function Spark({ x, y, size = 1 }: { x: number; y: number; size?: number }) {
  return (
    <g transform={`translate(${x} ${y}) scale(${size})`}>
      <path className="spark" fill="#ffce38" strokeWidth="3.5" d="M0-22Q3-3 17 0Q3 3 0 22Q-3 3-17 0Q-3-3 0-22Z"/>
    </g>
  )
}

function Quilt({ level, right }: { level: number; right: boolean }) {
  const tone = level < 0 ? 'cool' : level > 0 ? 'warm' : 'neutral'
  return (
    <g transform={right ? 'translate(640 0) scale(-1 1)' : undefined}>
      <g className={`quilt ${tone}`}>
        <path fill="var(--cover)" d="M320 222Q240 212 143 221Q110 223 99 248L45 366Q32 389 39 427Q42 444 67 446Q184 455 320 448Z"/>
        <path fill="var(--fold)" d="M320 386Q207 394 80 383Q46 380 45 407L43 435Q49 445 67 446Q184 455 320 448Z" stroke="none"/>
        <path fill="none" strokeWidth="3" d="M44 431L46 404Q47 378 80 383Q207 394 320 386M110 382l12-26M273 388l-3-14"/>
        <path fill="var(--cuff)" d="M320 212Q230 200 133 209Q104 210 96 227L88 248Q85 261 103 262Q212 255 320 266Z"/>
        <path fill="none" stroke="var(--stitch)" strokeWidth="3" strokeDasharray="8 10" d="M96 250Q208 243 312 254M52 430Q189 441 310 434"/>
        <path stroke="var(--stitch)" strokeWidth="3" d="M161 265L131 375M238 268L222 379M80 310Q185 305 312 316" />
      </g>
    </g>
  )
}

function Control({ side, level, change }: { side: string; level: number; change: (value: number) => void }) {
  const Icon = level < 0 ? Snowflake : level > 0 ? Sun : Thermometer
  return (
    <div className="control" role="group" aria-label={`${side} temperature demo`}>
      <button aria-label={`Cool ${side} side`} disabled={level === -10} onClick={() => change(level - 1)}><Minus /></button>
      <output aria-label={`${side} level`}>
        <Icon color={level < 0 ? '#275bee' : level > 0 ? '#e54d21' : 'currentColor'} />
        {level > 0 ? '+' : level < 0 ? '−' : ''}{Math.abs(level)}
      </output>
      <button aria-label={`Warm ${side} side`} disabled={level === 10} onClick={() => change(level + 1)}><Plus /></button>
    </div>
  )
}

export default function Hero() {
  const [left, setLeft] = useState(-3)
  const [right, setRight] = useState(2)
  return (
    <div className="demo">
      <svg className="bed" viewBox="0 0 640 510" fill="none" stroke="currentColor" strokeWidth="5" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        <ellipse cx="320" cy="470" rx="300" ry="26" fill="#dedaf7" stroke="none"/>
        <Spark x={63} y={137} />
        <Spark x={569} y={67} size={0.8} />
        <Spark x={591} y={189} size={1.2} />
        <Spark x={37} y={255} size={0.65} />
        <path fill="#aca1f7" d="M109 276V119Q109 79 153 79H487Q531 79 531 119V276Z"/>
        <path fill="#d0c8ff" d="M125 252V124Q125 95 156 95H484Q515 95 515 124V252Z"/>
        <TemperatureEffect x={212} level={left} />
        <TemperatureEffect x={428} level={right} />
        <g className="pillow"><Pillow right={false} /></g>
        <g className="pillow"><Pillow right /></g>
        <path fill="#9386df" d="M71 415L74 469Q75 479 88 479H106Q115 479 117 470L121 454H519L523 470Q525 479 534 479H552Q565 479 566 469L569 415Z"/>
        <Quilt level={left} right={false} />
        <Quilt level={right} right />
        <path fill="#fffef7" d="M302 386h36v31h-36z" strokeWidth="3" />
        <path fill="currentColor" stroke="none" fillRule="evenodd" d="M310 393h6v7h8q7 0 7 7v4h-21zM316 405v2h9q0-2-2-2z" />
      </svg>
      <div className="controls">
        <Control side="left" level={left} change={setLeft} />
        <Control side="right" level={right} change={setRight} />
      </div>
    </div>
  )
}
