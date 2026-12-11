/** One thing the bed measures through the night (Metric.swift). */

import type { MetricPoint, Session, Stat } from '@bedussi/hub-client';

export type Metric = 'heartRate' | 'breathingRate' | 'hrv' | 'movement' | 'bedTemperature';
export const metrics: Metric[] = ['heartRate', 'breathingRate', 'hrv', 'movement', 'bedTemperature'];

export const metricNames: Record<Metric, string> = {
  heartRate: 'Heart rate',
  breathingRate: 'Breath rate',
  hrv: 'HRV',
  movement: 'Movement',
  bedTemperature: 'Bed temperature',
};

export const metricSymbols: Record<Metric, string> = {
  heartRate: 'heart',
  breathingRate: 'lungs',
  hrv: 'waveform.path.ecg',
  movement: 'arrow.left.and.right',
  bedTemperature: 'thermometer.medium',
};

/** The night's figure from the hub's summary. Movement has none: its screen works it out from the points. */
export function metricStat(metric: Metric, session: Session): Stat | null {
  const s = session.summary;
  if (metric === 'movement') return null;
  if (metric !== 'bedTemperature') return metric === 'heartRate' ? s.hr : metric === 'breathingRate' ? s.br : s.hrv;
  return s.bedTemp;
}

/** Movement is the share of the window's seconds the sleeper was moving, 0 to 1. */
export function pointValue(metric: Metric, p: MetricPoint): number | null {
  if (metric === 'movement') return p.movement ?? null;
  return metric === 'heartRate' ? p.hr : metric === 'breathingRate' ? p.br : metric === 'hrv' ? p.hrv : p.bedTemp;
}

export function metricText(metric: Metric, value: number): string {
  switch (metric) {
    case 'heartRate':
      return `${value.toFixed(0)} bpm`;
    case 'breathingRate':
      return `${value.toFixed(1)} / min`;
    case 'hrv':
      return `${value.toFixed(0)} ms`;
    case 'movement':
      return shareText(value);
    case 'bedTemperature':
      return `${value.toFixed(1)}°C`;
  }
}

/** A share of time as a percentage: one decimal under 10 %, so a still night doesn't read 0. */
export function shareText(share: number): string {
  const pct = share * 100;
  return `${pct > 0 && pct < 9.95 ? pct.toFixed(1) : pct.toFixed(0)}%`;
}
