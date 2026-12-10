/** One thing the bed measures through the night (Metric.swift). */

import type { MetricPoint, Session, Stat } from '@bedussi/hub-client';

export type Metric = 'heartRate' | 'breathingRate' | 'hrv' | 'bedTemperature';
export const metrics: Metric[] = ['heartRate', 'breathingRate', 'hrv', 'bedTemperature'];

export const metricNames: Record<Metric, string> = {
  heartRate: 'Heart rate',
  breathingRate: 'Breath rate',
  hrv: 'HRV',
  bedTemperature: 'Bed temperature',
};

export const metricSymbols: Record<Metric, string> = {
  heartRate: 'heart',
  breathingRate: 'lungs',
  hrv: 'waveform.path.ecg',
  bedTemperature: 'thermometer.medium',
};

export function metricStat(metric: Metric, session: Session): Stat | null {
  const s = session.summary;
  if (metric !== 'bedTemperature') return metric === 'heartRate' ? s.hr : metric === 'breathingRate' ? s.br : s.hrv;
  if (!s.bedTemp) return null;
  return { ...s.bedTemp, avg: celsius(s.bedTemp.avg), low: celsius(s.bedTemp.low), high: celsius(s.bedTemp.high) };
}

export function pointValue(metric: Metric, p: MetricPoint): number | null {
  return metric === 'heartRate' ? p.hr : metric === 'breathingRate' ? p.br : metric === 'hrv' ? p.hrv : p.bedTemp === null ? null : celsius(p.bedTemp);
}

/**
 * The hub passes the Pod's bed temperature on as the sensor reports it,
 * which reads as hundredths of a degree (docs/RESEARCH.md); imported nights
 * are in °C already. No bed is ever over 100 °C, so scale only those.
 */
function celsius(value: number): number {
  return value > 100 ? value / 100 : value;
}

export function metricText(metric: Metric, value: number): string {
  switch (metric) {
    case 'heartRate':
      return `${value.toFixed(0)} bpm`;
    case 'breathingRate':
      return `${value.toFixed(1)} / min`;
    case 'hrv':
      return `${value.toFixed(0)} ms`;
    case 'bedTemperature':
      return `${value.toFixed(1)}°C`;
  }
}
