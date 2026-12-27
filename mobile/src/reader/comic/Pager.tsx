// SPDX-License-Identifier: AGPL-3.0-or-later
// Pages turned one view at a time, following the finger the way the book
// reads. A tap on either side turns the page that way, one in the middle
// shows or hides the bars; pinching or a double tap in the middle zooms in.

import { type ComicPage, tapZone } from '@cobia/shared/comics'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { StyleSheet, View } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import Animated, { Easing, cancelAnimation, useAnimatedStyle, useReducedMotion, useSharedValue, withDecay, withTiming } from 'react-native-reanimated'
import { scheduleOnRN } from 'react-native-worklets'
import { haptic } from '../../../modules/haptics'
import { useTheme } from '../../theme/ThemeProvider'
import { PageImage, useAspects } from './Page'
import type { ComicLook } from './prefs'

const MAX_ZOOM = 5
const TURN = { duration: 260, easing: Easing.bezier(0.2, 0.8, 0.2, 1) }

type Size = { w: number; h: number }

export function Pager({
  pages,
  views,
  at,
  size,
  url,
  rtl,
  fit,
  end,
  onGo,
  onTap,
  onTurned,
}: {
  pages: ComicPage[]
  views: number[][]
  /** The view on screen, or `views.length` for what comes after the last page. */
  at: number
  size: Size
  url: (p: ComicPage) => string
  rtl: boolean
  fit: ComicLook['fit']
  end: ReactNode
  onGo: (at: number) => void
  onTap: () => void
  onTurned: () => void
}) {
  const reduced = useReducedMotion()
  const { aspect, learn } = useAspects(pages)
  const { w, h } = size
  const way = rtl ? -1 : 1
  const last = views.length

  const boxOf = (view: number[]) => {
    const total = view.reduce((sum, i) => sum + aspect(i), 0) || 0.7
    const height = fit === 'width' ? w / total : Math.min(h, w / total)
    return { widths: view.map((i) => aspect(i) * height), width: total * height, height }
  }
  const box = views[at] ? boxOf(views[at]) : { width: 0, height: 0 }

  // Where between the views it is, and how the one on screen is zoomed and moved.
  const pos = useSharedValue(at)
  const scale = useSharedValue(1)
  const x = useSharedValue(0)
  const y = useSharedValue(0)
  /** A page taller than the screen starts at its top. */
  const top = Math.max(0, (box.height - h) / 2)
  const [zoomed, setZoomed] = useState(false)

  const was = useRef({ at, views })
  useEffect(() => {
    const near = was.current.views === views && Math.abs(at - was.current.at) <= 1
    was.current = { at, views }
    pos.value = near && !reduced ? withTiming(at, TURN) : at
    cancelAnimation(y)
    scale.value = 1
    x.value = 0
    setZoomed(false)
  }, [at, views, reduced, pos, scale, x, y])
  useEffect(() => {
    y.value = top
  }, [at, views, top, y])

  const reach = (s: number, content: number, screen: number) => {
    'worklet'
    return Math.max(0, (content * s - screen) / 2)
  }
  const clampTo = (v: number, m: number) => {
    'worklet'
    return Math.max(-m, Math.min(m, v))
  }

  const from = useSharedValue({ pos: at, x: 0, y: 0 })
  const pinchFrom = useSharedValue({ s: 1, x: 0, y: 0, fx: 0, fy: 0 })
  const pinching = useSharedValue(false)
  const doing = useSharedValue<'none' | 'turn' | 'move'>('none')

  const pan = Gesture.Pan()
    .minDistance(10)
    .maxPointers(1)
    .onStart((e) => {
      if (pinching.value) return
      cancelAnimation(x)
      cancelAnimation(y)
      from.value = { pos: pos.value, x: x.value, y: y.value }
      const down = Math.abs(e.translationY) > Math.abs(e.translationX)
      doing.value = scale.value > 1.01 || (down && top > 0) ? 'move' : down ? 'none' : 'turn'
    })
    .onUpdate((e) => {
      if (pinching.value) return
      if (doing.value === 'turn') {
        const to = from.value.pos - (way * e.translationX) / w
        // Past either end it only gives a little.
        pos.value = to < 0 ? to * 0.2 : to > last ? last + (to - last) * 0.2 : to
      } else if (doing.value === 'move') {
        x.value = clampTo(from.value.x + e.translationX, reach(scale.value, box.width, w))
        y.value = clampTo(from.value.y + e.translationY, reach(scale.value, box.height, h))
      }
    })
    .onEnd((e, ok) => {
      if (pinching.value) return
      if (doing.value === 'turn') {
        if (!ok) {
          pos.value = reduced ? at : withTiming(at, TURN)
          return
        }
        const flung = Math.abs(e.velocityX) > 400 && Math.sign(e.velocityX) === Math.sign(e.translationX)
        const by = flung || Math.abs(e.translationX) > w * 0.3 ? -way * Math.sign(e.translationX) : 0
        const to = Math.max(0, Math.min(last, at + by))
        pos.value = reduced ? to : withTiming(to, TURN)
        if (to !== at) {
          scheduleOnRN(onTurned)
          scheduleOnRN(onGo, to)
        }
      } else if (doing.value === 'move' && ok) {
        const mx = reach(scale.value, box.width, w)
        const my = reach(scale.value, box.height, h)
        x.value = withDecay({ velocity: e.velocityX, clamp: [-mx, mx] })
        y.value = withDecay({ velocity: e.velocityY, clamp: [-my, my] })
      }
    })
    .onFinalize(() => {
      doing.value = 'none'
    })

  const resetZoom = () => {
    'worklet'
    scale.value = withTiming(1)
    x.value = withTiming(0)
    y.value = withTiming(clampTo(y.value, top))
  }

  const pinch = Gesture.Pinch()
    .enabled(at < last)
    .onStart((e) => {
      pinching.value = true
      doing.value = 'none'
      cancelAnimation(scale)
      cancelAnimation(x)
      cancelAnimation(y)
      pos.value = at
      pinchFrom.value = { s: scale.value, x: x.value, y: y.value, fx: e.focalX - w / 2, fy: e.focalY - h / 2 }
    })
    .onUpdate((e) => {
      const s = Math.max(0.9, Math.min(MAX_ZOOM, pinchFrom.value.s * e.scale))
      const fx = e.focalX - w / 2
      const fy = e.focalY - h / 2
      const k = s / pinchFrom.value.s
      scale.value = s
      x.value = clampTo(fx - (pinchFrom.value.fx - pinchFrom.value.x) * k, reach(s, box.width, w))
      y.value = clampTo(fy - (pinchFrom.value.fy - pinchFrom.value.y) * k, reach(s, box.height, h))
    })
    .onEnd(() => {
      if (scale.value < 1.05) {
        resetZoom()
        scheduleOnRN(setZoomed, false)
      } else scheduleOnRN(setZoomed, true)
    })
    .onFinalize(() => {
      pinching.value = false
    })

  const zoomOut = () => {
    scale.value = withTiming(1)
    x.value = withTiming(0)
    y.value = withTiming(Math.max(-top, Math.min(top, y.value)))
    setZoomed(false)
  }

  const zoomIn = (tx: number, ty: number) => {
    const s = 2.5
    const [fx, fy] = [tx - w / 2, ty - h / 2]
    const y0 = y.value
    scale.value = withTiming(s, TURN)
    x.value = withTiming(clampTo(-fx * (s - 1), reach(s, box.width, w)), TURN)
    y.value = withTiming(clampTo(fy - (fy - y0) * s, reach(s, box.height, h)), TURN)
    setZoomed(true)
  }

  const tapped = useRef({ t: 0, x: 0, y: 0 })
  // Where it's been turned to, which quick taps get ahead of what's rendered.
  const turned = useRef(at)
  turned.current = at
  const onTouch = (tx: number, ty: number) => {
    if (at === last) return
    const now = Date.now()
    const twice = now - tapped.current.t < 300 && Math.hypot(tx - tapped.current.x, ty - tapped.current.y) < 40
    tapped.current = { t: twice ? 0 : now, x: tx, y: ty }
    const zone = tapZone(tx, w)
    if (zoomed || zone === 'middle') {
      if (twice) {
        haptic('tick')
        if (zoomed) zoomOut()
        else zoomIn(tx, ty)
        return
      }
      return onTap()
    }
    const to = turned.current + (zone === 'right' ? 1 : -1) * way
    if (to < 0 || to > last) return
    turned.current = to
    haptic('tick')
    onTurned()
    onGo(to)
  }
  const tap = Gesture.Tap()
    .maxDuration(300)
    .maxDistance(10)
    .onEnd((e, ok) => {
      if (ok) scheduleOnRN(onTouch, e.x, e.y)
    })

  // In its own widths, so it's right the moment the screen is turned.
  const track = useAnimatedStyle(() => ({ transform: [{ translateX: `${-way * pos.value * 100}%` }] }))
  const moved = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }, { translateY: y.value }, { scale: scale.value }] }))

  const near = []
  for (let v = Math.max(0, at - 1); v <= Math.min(last, at + 1); v++) near.push(v)

  return (
    <GestureDetector gesture={Gesture.Simultaneous(pan, pinch, tap)}>
      <View style={[StyleSheet.absoluteFill, { overflow: 'hidden' }]} collapsable={false}>
        <Animated.View style={[StyleSheet.absoluteFill, track]}>
          {near.map((v) => {
            const view = views[v]
            return (
              <View
                key={v}
                pointerEvents={v === at ? 'auto' : 'none'}
                accessibilityElementsHidden={v !== at}
                importantForAccessibility={v === at ? 'auto' : 'no-hide-descendants'}
                style={{ position: 'absolute', top: 0, bottom: 0, left: `${way * v * 100}%`, width: '100%', alignItems: 'center', justifyContent: 'center' }}
              >
                {view ? (
                  <Animated.View style={v === at ? moved : { transform: [{ translateY: Math.max(0, (boxOf(view).height - h) / 2) }] }}>
                    <Spread view={view} box={boxOf(view)} pages={pages} url={url} rtl={rtl} sharp={zoomed && v === at && view.length === 1} onAspect={learn} />
                  </Animated.View>
                ) : (
                  end
                )}
              </View>
            )
          })}
        </Animated.View>
      </View>
    </GestureDetector>
  )
}

/** A page, or two that face each other. */
function Spread({
  view,
  box,
  pages,
  url,
  rtl,
  sharp,
  onAspect,
}: {
  view: number[]
  box: { widths: number[]; width: number; height: number }
  pages: ComicPage[]
  url: (p: ComicPage) => string
  rtl: boolean
  sharp: boolean
  onAspect: (i: number, a: number) => void
}) {
  const { tokens } = useTheme()
  const fold = rtl ? box.widths[1] : box.widths[0]
  return (
    <View style={{ width: box.width, height: box.height, flexDirection: rtl ? 'row-reverse' : 'row', boxShadow: `0px 0px 0px 1px ${tokens.line}` }}>
      {view.map((i, n) => (
        <PageImage key={i} src={url(pages[i])} number={i + 1} sharp={sharp} style={{ width: box.widths[n], height: box.height }} onAspect={(a) => onAspect(i, a)} />
      ))}
      {view.length > 1 && (
        <View
          pointerEvents="none"
          style={{
            position: 'absolute',
            top: 0,
            bottom: 0,
            left: fold - box.width * 0.03,
            width: box.width * 0.06,
            experimental_backgroundImage: 'linear-gradient(to right, transparent, rgba(0, 0, 0, 0.16) 50%, transparent)',
          }}
        />
      )}
    </View>
  )
}
