// SPDX-License-Identifier: AGPL-3.0-or-later

import { type ComicPage, aspectOf } from '@cobia/shared/comics'
import { useCallback, useEffect, useState } from 'react'
import { StyleSheet, Text, View, type ViewStyle } from 'react-native'
import { Img } from '../../components/Img'
import { Button, Spinner } from '../../components/ui'
import { useTheme } from '../../theme/ThemeProvider'

/**
 * A page's picture, in a box its size from the start, with a way to try again
 * when it doesn't come. It's decoded at the size it's shown; `sharp` puts it
 * there whole as well, for zooming in on.
 */
export function PageImage({ src, number, style, sharp = false, onAspect }: { src: string; number: number; style: ViewStyle; sharp?: boolean; onAspect: (aspect: number) => void }) {
  const { tokens } = useTheme()
  const [state, setState] = useState<'loading' | 'shown' | 'failed'>('loading')
  const [attempt, setAttempt] = useState(0)
  const [slow, setSlow] = useState(false)
  useEffect(() => setState('loading'), [src])
  useEffect(() => {
    if (state !== 'loading') return setSlow(false)
    const t = setTimeout(() => setSlow(true), 300)
    return () => clearTimeout(t)
  }, [state])
  return (
    <View style={[{ backgroundColor: state === 'shown' ? undefined : tokens.raised, overflow: 'hidden' }, style]}>
      {state === 'failed' ? (
        <View style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center', gap: 12, padding: 16 }]}>
          <Text className="font-sans text-center text-sm text-ink-2">Page {number} didn't load</Text>
          <Button
            onPress={() => {
              setState('loading')
              setAttempt((n) => n + 1)
            }}
          >
            Try again
          </Button>
        </View>
      ) : (
        <Img
          key={attempt}
          src={src}
          accessibilityLabel={`Page ${number}`}
          contentFit="fill"
          transition={120}
          style={StyleSheet.absoluteFill}
          onLoad={(e) => {
            setState('shown')
            const { width, height } = e.source
            if (width && height) onAspect(width / height)
          }}
          onError={() => setState('failed')}
        />
      )}
      {sharp && state === 'shown' && <Img src={src} contentFit="fill" transition={0} cachePolicy="disk" allowDownscaling={false} style={StyleSheet.absoluteFill} />}
      {state === 'loading' && slow && (
        <View style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center' }]}>
          <Spinner />
        </View>
      )}
    </View>
  )
}

/** The pages' shapes: as the server measured them, or as they turn out to be. */
export function useAspects(pages: ComicPage[]) {
  const [learned, setLearned] = useState<Record<number, number>>({})
  const aspect = useCallback((i: number) => learned[i] ?? aspectOf(pages[i]), [learned, pages])
  const learn = useCallback(
    (i: number, a: number) => {
      if (!pages[i].w) setLearned((was) => (Math.abs((was[i] ?? 0) - a) < 0.005 ? was : { ...was, [i]: a }))
    },
    [pages],
  )
  return { aspect, learn }
}
