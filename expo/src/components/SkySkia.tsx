/**
 * The drifting sky, drawn by Skia: a port of SkyRenderer.swift's Metal
 * shader (Paper Shaders' Mesh Gradient) to SkSL. Colour spots drift, warp
 * and swirl under film grain, at 30 frames a second, 0.2 animation seconds
 * per real second. Holds a still frame under Reduce Motion and while the
 * app is in the background.
 *
 * The shader is from Paper Shaders (https://github.com/paper-design/shaders,
 * packages/shaders/src/shaders/mesh-gradient.ts), licensed under the Apache
 * License, Version 2.0: https://www.apache.org/licenses/LICENSE-2.0
 */

import { Canvas, Fill, Shader, Skia } from '@shopify/react-native-skia';
import { useEffect, useState } from 'react';
import { AccessibilityInfo, AppState, PixelRatio, StyleSheet, View, type LayoutChangeEvent } from 'react-native';
import { Easing, useDerivedValue, useFrameCallback, useSharedValue, withTiming } from 'react-native-reanimated';

import type { RGB } from '@/design/sky';

const source = `
uniform float2 size;
uniform float time;
uniform float pointScale;
uniform float grainOverlay;
uniform float3 c0;
uniform float3 c1;
uniform float3 c2;
uniform float3 c3;

const float distortion = 0.85;
const float swirl = 0.5;
const float grainMixer = 0.3;

float2 rotate(float2 uv, float th) {
  return float2x2(float2(cos(th), sin(th)), float2(-sin(th), cos(th))) * uv;
}

float hash21(float2 p) {
  p = fract(p * float2(0.3183099, 0.3678794)) + 0.1;
  p += dot(p, p + 19.19);
  return fract(p.x * p.y);
}

float valueNoise(float2 st) {
  float2 i = floor(st);
  float2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + float2(1.0, 0.0));
  float c = hash21(i + float2(0.0, 1.0));
  float d = hash21(i + float2(1.0, 1.0));
  float2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

float2 getPosition(int i, float t) {
  float a = float(i) * .37;
  float b = .6 + fract(float(i) / 3.) * .9;
  float c = .8 + fract(float(i + 1) / 4.);
  return .5 + .5 * float2(sin(t * b + a), cos(t * c + a * 1.5));
}

float3 colorAt(int i) {
  if (i == 0) return c0;
  if (i == 1) return c1;
  if (i == 2) return c2;
  return c3;
}

half4 main(float2 pos) {
  float2 uv = float2(pos.x / size.x, 1.0 - pos.y / size.y);
  float2 grainUV = pos;
  float2 pixel = pos * pointScale;

  float mixerGrain = .4 * grainMixer * (valueNoise(grainUV) - .5);

  float t = .5 * (time + 41.5);

  float radius = smoothstep(0., 1., length(uv - .5));
  float center = 1. - radius;
  for (int k = 1; k <= 2; k++) {
    float i = float(k);
    uv.x += distortion * center / i * sin(t + i * .4 * smoothstep(.0, 1., uv.y)) * cos(.2 * t + i * 2.4 * smoothstep(.0, 1., uv.y));
    uv.y += distortion * center / i * cos(t + i * 2. * smoothstep(.0, 1., uv.x));
  }

  float2 uvRotated = rotate(uv - .5, -3. * swirl * radius) + .5;

  float3 color = float3(0.);
  float totalWeight = 0.;
  for (int i = 0; i < 4; i++) {
    float2 p = getPosition(i, t) + mixerGrain;
    float dist = pow(length(uvRotated - p), 3.5);
    float weight = 1. / (dist + 1e-3);
    color += colorAt(i) * weight;
    totalWeight += weight;
  }
  color /= max(1e-4, totalWeight);

  if (grainOverlay > 0.) {
    float grain = valueNoise(rotate(grainUV, 1.) + float2(3.));
    grain = mix(grain, valueNoise(rotate(grainUV, 2.) + float2(-1.)), .5);
    grain = pow(grain, 1.3);
    float grainV = grain * 2. - 1.;
    float strength = pow(grainOverlay * abs(grainV), .8);
    color = mix(color, float3(step(0., grainV)), .35 * strength);
  }

  color += 1. / 256. * (fract(sin(dot(.014 * pixel, float2(12.9898, 78.233))) * 43758.5453123) - .5);
  return half4(half3(color), 1.0);
}
`;

const made = Skia.RuntimeEffect.Make(source);
if (!made) throw new Error('The sky shader did not compile');
const effect = made;

/** Animation seconds per real second. */
const speed = 0.2;
/** Slow colour drift: 30 frames a second is smooth enough. */
const frameMs = 1000 / 30;

type Four = [RGB, RGB, RGB, RGB];

function flat(colors: Four): number[] {
  return colors.flatMap((c) => [c[0], c[1], c[2]]);
}

export default function SkySkia({ colors, grain }: { colors: Four; grain: number }) {
  const [size, setSize] = useState({ width: 0, height: 0 });
  const time = useSharedValue(0);
  const elapsed = useSharedValue(0);
  const from = useSharedValue(flat(colors));
  const to = useSharedValue(flat(colors));
  const progress = useSharedValue(1);
  const grainValue = useSharedValue(grain);
  const scale = PixelRatio.get();

  // A change of mood crosses over a second, from wherever the sky is now.
  const key = flat(colors).join(',');
  useEffect(() => {
    const next = flat(colors);
    const p = progress.value;
    from.value = from.value.map((a, i) => a + ((to.value[i] ?? a) - a) * p);
    to.value = next;
    progress.value = 0;
    progress.value = withTiming(1, { duration: 1000, easing: Easing.inOut(Easing.ease) });
    grainValue.value = withTiming(grain, { duration: 1000 });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, grain]);

  const frame = useFrameCallback((info) => {
    const delta = Math.min(info.timeSincePreviousFrame ?? 0, 100);
    elapsed.value += delta;
    if (elapsed.value >= frameMs) {
      time.value = (time.value + (elapsed.value / 1000) * speed) % 3600;
      elapsed.value = 0;
    }
  }, false);

  useEffect(() => {
    let reduceMotion = false;
    let active = AppState.currentState === 'active';
    const update = () => frame.setActive(active && !reduceMotion);
    AccessibilityInfo.isReduceMotionEnabled()
      .then((on) => {
        reduceMotion = on;
        update();
      })
      .catch(update);
    const motion = AccessibilityInfo.addEventListener('reduceMotionChanged', (on) => {
      reduceMotion = on;
      update();
    });
    const app = AppState.addEventListener('change', (state) => {
      active = state === 'active';
      update();
    });
    update();
    return () => {
      motion.remove();
      app.remove();
      frame.setActive(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const uniforms = useDerivedValue(() => {
    const p = progress.value;
    const a = from.value;
    const b = to.value;
    const at = (i: number) => (a[i] ?? 0) + ((b[i] ?? 0) - (a[i] ?? 0)) * p;
    return {
      size: [Math.max(size.width, 1), Math.max(size.height, 1)],
      time: time.value,
      pointScale: scale,
      grainOverlay: grainValue.value,
      c0: [at(0), at(1), at(2)],
      c1: [at(3), at(4), at(5)],
      c2: [at(6), at(7), at(8)],
      c3: [at(9), at(10), at(11)],
    };
  }, [size.width, size.height]);

  const onLayout = (e: LayoutChangeEvent) => {
    const { width, height } = e.nativeEvent.layout;
    setSize({ width, height });
  };

  return (
    <View style={StyleSheet.absoluteFill} onLayout={onLayout} pointerEvents="none">
      {size.width > 0 && (
        <Canvas style={StyleSheet.absoluteFill}>
          <Fill>
            <Shader source={effect} uniforms={uniforms} />
          </Fill>
        </Canvas>
      )}
    </View>
  );
}
