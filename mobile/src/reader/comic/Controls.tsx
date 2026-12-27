// SPDX-License-Identifier: AGPL-3.0-or-later
// What's over the pages: the scrubber, the reading settings and the grid of
// every page.

import { type Chapter, chapterAt } from '@cobia/shared/books'
import { type ComicPage, type ComicPrefs, alongOf, aspectOf, isWide, pageLabel, smallPage, viewAlong, viewOf } from '@cobia/shared/comics'
import { language } from '@cobia/shared/format'
import { type ReactNode, useMemo, useRef, useState } from 'react'
import { FlatList, PixelRatio, Pressable, Text, View, useWindowDimensions } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { haptic } from '../../../modules/haptics'
import type { BookCard } from '../../books'
import { Img } from '../../components/Img'
import { Segmented, Select, Toggle } from '../../components/ui'
import { Glass } from '../../effects/Glass'
import { Squircle } from '../../effects/Squircle'
import { useTheme } from '../../theme/ThemeProvider'
import { withAlpha } from '../../theme/materials'
import type { ComicLook } from './prefs'

export const thumb = (url: string, width: number) => smallPage(url, width * Math.min(PixelRatio.get(), 2))
/** The view a finger on the scrubber is at, and where on the screen the finger is. */
export type Drag = { view: number; x: number }

/** Where in the comic a view is: drag along it. */
export function Scrubber({
  pages,
  views,
  at,
  chapters,
  rtl,
  drag,
  onDrag,
  onGo,
}: {
  pages: ComicPage[]
  views: number[][]
  at: number
  chapters: Chapter[]
  rtl: boolean
  drag: Drag | null
  onDrag: (drag: Drag | null) => void
  onGo: (view: number) => void
}) {
  const { tokens } = useTheme()
  const [w, setW] = useState(0)
  const under = (x: number) => viewAlong(x / Math.max(1, w), views.length, rtl)
  const lastView = useRef<number | null>(null)
  const move = (e: { x: number; absoluteX: number }) => {
    const view = under(e.x)
    if (view !== lastView.current) {
      lastView.current = view
      haptic('tick')
    }
    onDrag({ view, x: e.absoluteX })
  }
  const gesture = Gesture.Pan()
    .runOnJS(true)
    .minDistance(0)
    .hitSlop({ horizontal: 12 })
    .onBegin(move)
    .onUpdate(move)
    .onEnd((e, success) => {
      if (success) onGo(under(e.x))
    })
    .onFinalize(() => {
      lastView.current = null
      onDrag(null)
    })
  const shown = drag?.view ?? Math.min(at, views.length - 1)
  return (
    <GestureDetector gesture={gesture}>
      <View
        className="h-14 flex-1 justify-center"
        onLayout={(e) => setW(e.nativeEvent.layout.width)}
        collapsable={false}
        accessible
        accessibilityRole="adjustable"
        accessibilityLabel="Page"
        accessibilityValue={{ min: 1, max: pages.length, now: (views[shown]?.[0] ?? 0) + 1 }}
        accessibilityActions={[{ name: 'increment' }, { name: 'decrement' }]}
        onAccessibilityAction={(e) => onGo(Math.max(0, Math.min(views.length - 1, at + (e.nativeEvent.actionName === 'increment' ? 1 : -1))))}
      >
        <View style={{ height: drag ? 8 : 4, borderRadius: 4, overflow: 'hidden', backgroundColor: withAlpha(tokens.ink, 0.15) }}>
          <View style={{ position: 'absolute', top: 0, bottom: 0, [rtl ? 'right' : 'left']: 0, width: alongOf(shown, views.length, false) * w, backgroundColor: tokens.ink }} />
          {chapters.map(
            (c) => c.block > 0 && <View key={c.block} style={{ position: 'absolute', top: 0, bottom: 0, width: 2, left: alongOf(viewOf(views, c.block), views.length, rtl) * w - 1, backgroundColor: tokens.canvas }} />,
          )}
        </View>
        <View
          pointerEvents="none"
          style={{ position: 'absolute', left: alongOf(shown, views.length, rtl) * w - 8, width: 16, height: 16, borderRadius: 8, backgroundColor: tokens.ink, transform: [{ scale: drag ? 1.25 : 1 }] }}
        />
      </View>
    </GestureDetector>
  )
}

const PEEK = 150

/** The pages under a finger on the scrubber, over it. (The bar would clip them.) */
export function Peek({ drag, pages, views, chapters, url, rtl, room, bottom }: { drag: Drag; pages: ComicPage[]; views: number[][]; chapters: Chapter[]; url: (p: ComicPage) => string; rtl: boolean; room: number; bottom: number }) {
  const { tokens } = useTheme()
  const view = views[drag.view]
  if (!view) return null
  const wide = (i: number) => Math.max(0.3, aspectOf(pages[i])) * PEEK
  const width = Math.max(130, view.reduce((sum, i) => sum + wide(i), 0)) + 12
  const chapter = chapterAt(chapters, view[0])
  return (
    <View pointerEvents="none" style={{ position: 'absolute', bottom, width, left: Math.max(12, Math.min(room - width - 12, drag.x - width / 2)) }}>
      <Glass overPages radius={12} className="p-1.5">
        <View style={{ flexDirection: rtl ? 'row-reverse' : 'row', justifyContent: 'center', borderRadius: 6, overflow: 'hidden' }}>
          {view.map((i) => (
            <Img key={i} src={thumb(url(pages[i]), 128)} contentFit="cover" transition={0} style={{ height: PEEK, width: wide(i), backgroundColor: tokens.raised }} />
          ))}
        </View>
        <Text className="font-sans mt-1.5 text-center text-xs text-ink" style={{ fontVariant: ['tabular-nums'] }}>
          {pageLabel(view)}
        </Text>
        {chapter && (
          <Text className="font-sans text-center text-2xs text-ink-2" numberOfLines={1}>
            {chapter.title}
          </Text>
        )}
      </Glass>
    </View>
  )
}

function Setting({ label, children }: { label: string; children: ReactNode }) {
  return (
    <View className="gap-2">
      <Text className="font-sans text-sm text-ink">{label}</Text>
      {children}
    </View>
  )
}

export function Settings({
  prefs,
  look,
  wide,
  editions,
  current,
  onPrefs,
  onLook,
  onEdition,
}: {
  prefs: ComicPrefs
  look: ComicLook
  wide: boolean
  /** It in each language there is, when there's more than one, and which this is. */
  editions: BookCard[]
  current: number
  onPrefs: (by: Partial<ComicPrefs>) => void
  onLook: (by: Partial<ComicLook>) => void
  onEdition: (id: number) => void
}) {
  return (
    <View className="gap-5 pb-3 pt-1">
      {editions.length > 1 && (
        <Setting label="Language">
          <Select title="Language" value={String(current)} options={editions.map((b) => ({ value: String(b.id), label: language(b.language) ?? 'Unknown' }))} onChange={(id) => onEdition(Number(id))} />
        </Setting>
      )}
      <Setting label="Layout">
        <Segmented
          optimistic={false}
          value={prefs.layout}
          onChange={(layout) => onPrefs({ layout })}
          options={[
            { value: 'single', label: 'One page' },
            { value: 'double', label: 'Two pages' },
            { value: 'strip', label: 'Strip' },
          ]}
        />
      </Setting>
      {prefs.layout !== 'strip' && (
        <Setting label="Direction">
          <Segmented
            optimistic={false}
            value={prefs.rtl ? 'rtl' : 'ltr'}
            onChange={(d) => onPrefs({ rtl: d === 'rtl' })}
            options={[
              { value: 'ltr', label: 'Left to right' },
              { value: 'rtl', label: 'Right to left' },
            ]}
          />
        </Setting>
      )}
      {prefs.layout !== 'strip' && wide && (
        <Setting label="Fit to">
          <Segmented
            optimistic={false}
            value={look.fit}
            onChange={(fit) => onLook({ fit })}
            options={[
              { value: 'screen', label: 'Screen' },
              { value: 'width', label: 'Width' },
            ]}
          />
        </Setting>
      )}
      <Setting label="Background">
        <Segmented
          optimistic={false}
          value={look.backdrop}
          onChange={(backdrop) => onLook({ backdrop })}
          options={[
            { value: 'theme', label: 'Theme' },
            { value: 'black', label: 'Black' },
            { value: 'white', label: 'White' },
          ]}
        />
      </Setting>
      {prefs.layout === 'double' && (
        <View className="flex-row items-center gap-3 border-t border-line pt-4">
          <View className="flex-1">
            <Text className="font-sans text-sm text-ink">First page on its own</Text>
            <Text className="font-sans mt-0.5 text-xs text-ink-3">Change this if spreads don't line up.</Text>
          </View>
          <Toggle value={prefs.cover} onChange={(cover) => onPrefs({ cover })} label="First page on its own" />
        </View>
      )}
    </View>
  )
}

const GAP = 10

/** Every page small, a chapter at a time, to go straight to one. */
export function Grid({ pages, chapters, url, current, rtl, onPick }: { pages: ComicPage[]; chapters: Chapter[]; url: (p: ComicPage) => string; current: number[]; rtl: boolean; onPick: (page: number) => void }) {
  const { tokens } = useTheme()
  const { width, height } = useWindowDimensions()
  const insets = useSafeAreaInsets()
  const room = width - insets.left - insets.right - 32
  const columns = Math.max(3, Math.floor((room + GAP) / (104 + GAP)))
  const tile = (room - (columns - 1) * GAP) / columns
  const rowHeight = tile / 0.7 + 24 + GAP

  type Row = { key: string; title?: string; pages: number[]; height: number; top: number }
  const rows = useMemo(() => {
    const out: Row[] = []
    let top = 0
    const push = (row: Omit<Row, 'top'>) => {
      out.push({ ...row, top })
      top += row.height
    }
    const starts = [...new Set([0, ...chapters.map((c) => c.block)])].filter((i) => i < pages.length).sort((a, b) => a - b)
    starts.forEach((from, n) => {
      const title = chapters.find((c) => c.block === from)?.title
      if (title) push({ key: `t${from}`, title, pages: [], height: 40 })
      const to = starts[n + 1] ?? pages.length
      for (let i = from; i < to; i += columns) push({ key: `p${i}`, pages: Array.from({ length: Math.min(columns, to - i) }, (_, k) => i + k), height: rowHeight })
    })
    return out
  }, [pages, chapters, columns, rowHeight])

  const start = Math.max(0, rows.findIndex((r) => r.pages.includes(current[0] ?? 0)) - 1)
  return (
    <FlatList
      data={rows}
      style={{ height: height * 0.72 }}
      showsVerticalScrollIndicator={false}
      keyExtractor={(r) => r.key}
      initialScrollIndex={start}
      getItemLayout={(_, i) => ({ length: rows[i].height, offset: rows[i].top, index: i })}
      windowSize={5}
      renderItem={({ item: row }) =>
        row.title ? (
          <View style={{ height: row.height, justifyContent: 'center' }}>
            <Text className="font-sans text-sm font-medium text-ink" numberOfLines={1}>
              {row.title}
            </Text>
          </View>
        ) : (
          <View style={{ height: row.height, flexDirection: rtl ? 'row-reverse' : 'row', gap: GAP }}>
            {row.pages.map((i) => {
              const on = current.includes(i)
              return (
                <Pressable
                  key={i}
                  accessibilityRole="button"
                  accessibilityLabel={`Page ${i + 1}`}
                  accessibilityState={{ selected: on }}
                  onPress={() => {
                    haptic('press')
                    onPick(i)
                  }}
                  style={{ width: tile }}
                >
                  <View style={{ borderRadius: 11, padding: 3, backgroundColor: on ? tokens.accent : undefined }}>
                    <Squircle radius={8} edge className="bg-raised" style={{ aspectRatio: 0.7 }}>
                      <Img src={thumb(url(pages[i]), isWide(pages[i]) ? 320 : 160)} contentFit="cover" style={{ flex: 1 }} />
                    </Squircle>
                  </View>
                  <Text className={`font-sans mt-1 text-center text-xs ${on ? 'font-medium text-ink' : 'text-ink-3'}`} style={{ fontVariant: ['tabular-nums'] }}>
                    {i + 1}
                  </Text>
                </Pressable>
              )
            })}
          </View>
        )
      }
    />
  )
}
