// SPDX-License-Identifier: AGPL-3.0-or-later
// The pages one under another, as webtoons are drawn.

import type { ComicPage } from '@cobia/shared/comics'
import { type ReactNode, type Ref, useImperativeHandle, useMemo, useRef } from 'react'
import { FlatList, View } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import { PageImage, useAspects } from './Page'

export type StripHandle = { go: (page: number) => void }

/** Where on the screen the page being read is, from its top. */
const LINE = 0.35
/** Wider than this, a strip is a column in the middle. */
const COLUMN = 720

export function Strip({
  ref,
  pages,
  start,
  size,
  url,
  end,
  onPage,
  onTap,
  onScrolled,
}: {
  ref: Ref<StripHandle>
  pages: ComicPage[]
  start: number
  size: { w: number; h: number }
  url: (p: ComicPage) => string
  end: ReactNode
  /** The page being read, and whether the last one's bottom has been reached. */
  onPage: (page: number, done: boolean) => void
  onTap: () => void
  /** Scrolled by a finger, on (1) or back (-1). */
  onScrolled: (way: 1 | -1) => void
}) {
  const list = useRef<FlatList<ComicPage>>(null)
  const { aspect, learn } = useAspects(pages)
  const width = Math.min(size.w, COLUMN)
  const tops = useMemo(() => {
    const out = [0]
    for (let i = 0; i < pages.length; i++) out.push(out[i] + width / aspect(i))
    return out
  }, [pages, width, aspect])

  useImperativeHandle(ref, () => ({ go: (page) => list.current?.scrollToOffset({ offset: tops[page], animated: false }) }))

  const last = useRef({ page: start, done: false, y: tops[start], touched: false })
  const onScroll = (y: number) => {
    const l = last.current
    if (l.touched && Math.abs(y - l.y) > 24) {
      onScrolled(y > l.y ? 1 : -1)
      l.y = y
    } else if (!l.touched) l.y = y
    const line = y + Math.min(y, size.h * LINE)
    let lo = 0
    let hi = pages.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if (tops[mid] <= line) lo = mid
      else hi = mid - 1
    }
    const done = y + size.h >= tops[pages.length] - 8
    if (lo === l.page && done === l.done) return
    last.current = { ...l, page: lo, done }
    onPage(lo, done)
  }

  const tap = Gesture.Tap()
    .maxDistance(10)
    .runOnJS(true)
    .onEnd((_, ok) => {
      if (ok) onTap()
    })

  return (
    <GestureDetector gesture={tap}>
      <FlatList
        // Laid out again from the page being read when the screen turns.
        key={width}
        ref={list}
        data={pages}
        keyExtractor={(_, i) => String(i)}
        initialScrollIndex={last.current.page}
        initialNumToRender={2}
        windowSize={5}
        removeClippedSubviews
        getItemLayout={(_, i) => ({ length: tops[i + 1] - tops[i], offset: tops[i], index: i })}
        showsVerticalScrollIndicator={false}
        scrollEventThrottle={32}
        onScrollBeginDrag={() => {
          last.current.touched = true
        }}
        onScrollEndDrag={(e) => {
          if (Math.abs(e.nativeEvent.velocity?.y ?? 0) < 0.05) last.current.touched = false
        }}
        onMomentumScrollBegin={() => {
          last.current.touched = true
        }}
        onMomentumScrollEnd={() => {
          last.current.touched = false
        }}
        onScroll={(e) => onScroll(e.nativeEvent.contentOffset.y)}
        renderItem={({ item, index }) => (
          <View style={{ alignItems: 'center' }}>
            <PageImage src={url(item)} number={index + 1} style={{ width, height: tops[index + 1] - tops[index] }} onAspect={(a) => learn(index, a)} />
          </View>
        )}
        ListFooterComponent={<View style={{ minHeight: size.h * 0.6, alignItems: 'center', justifyContent: 'center', paddingVertical: 48 }}>{end}</View>}
      />
    </GestureDetector>
  )
}
