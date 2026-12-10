/**
 * Pressables with the iOS app's press feel: KeyPressStyle (the key dips and
 * brightens while held) and the plain fade of ActionStyle.
 */

import { useState, type ReactNode } from 'react';
import { Animated, Pressable, StyleSheet, type PressableProps, type StyleProp, type ViewStyle } from 'react-native';

import { motion } from '@/design';

type Props = Omit<PressableProps, 'style' | 'children'> & {
  children?: ReactNode;
  style?: StyleProp<ViewStyle>;
  /** Corner radius of the brightening overlay. */
  radius?: number;
};

/** A key that dips while it is held. */
export function KeyPress({ children, style, radius = 12, disabled, ...rest }: Props) {
  const pressed = useState(() => new Animated.Value(0))[0];
  const to = (value: number) =>
    Animated.timing(pressed, { toValue: value, duration: motion.pressMs, useNativeDriver: true }).start();
  return (
    <Pressable
      {...rest}
      disabled={disabled}
      onPressIn={(e) => {
        to(1);
        rest.onPressIn?.(e);
      }}
      onPressOut={(e) => {
        to(0);
        rest.onPressOut?.(e);
      }}
    >
      <Animated.View
        style={[
          style,
          {
            opacity: disabled ? motion.disabledOpacity : 1,
            transform: [{ scale: pressed.interpolate({ inputRange: [0, 1], outputRange: [1, motion.pressScale] }) }],
          },
        ]}
      >
        {children}
        <Animated.View
          pointerEvents="none"
          style={[StyleSheet.absoluteFill, { borderRadius: radius, backgroundColor: 'white', opacity: pressed.interpolate({ inputRange: [0, 1], outputRange: [0, motion.pressBrightness] }) }]}
        />
      </Animated.View>
    </Pressable>
  );
}

/** A plain tappable area that fades a little while held. */
export function Tap({ children, style, disabled, ...rest }: Props & { pressedOpacity?: number }) {
  const { pressedOpacity = 0.6 } = rest as { pressedOpacity?: number };
  return (
    <Pressable {...rest} disabled={disabled} style={({ pressed }) => [style, { opacity: pressed ? pressedOpacity : 1 }]}>
      {children}
    </Pressable>
  );
}
