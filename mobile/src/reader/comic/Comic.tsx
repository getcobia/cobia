// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics and manga (web/src/books/comic): a page at a time, two facing pages
// once the phone is turned on its side, or one long strip. Where it's read to
// is kept in pages (packages/shared/src/comics.ts), so the web, or another
// phone, opens on the same one.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { type BookDocument, chapterAt, createProgressSaver, editionsOf, fileUrl, nextInSeries } from '@cobia/shared/books'
import { type ComicPage, pageAt, pageLabel, pagesOf, positionAt, viewOf, viewsOf } from '@cobia/shared/comics'
import { Image } from 'expo-image'
import { type Href, useRouter } from 'expo-router'
import { ArrowLeft, BookOpen, LayoutGrid, List, RotateCcw, SlidersHorizontal } from 'lucide-react-native'
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AppState, Pressable, ScrollView, Text, View } from 'react-native'
import Animated, { Easing, useAnimatedStyle, useReducedMotion, useSharedValue, withTiming } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { setImmersive, setOrientation } from '../../../modules/player'
import { type BookCard, type BookDetail, SaveReading, booksQuery, patchReading } from '../../books'
import { BookCover } from '../../components/BookTile'
import { Sheet } from '../../components/Sheet'
import { Button, IconButton, Panel } from '../../components/ui'
import { BlurArea, Glass, GlassScope } from '../../effects/Glass'
import { Squircle } from '../../effects/Squircle'
import { resolve } from '../../lib/address'
import { authHeaders } from '../../lib/graphql'
import { useApi, useConnection } from '../../session'
import { useTheme } from '../../theme/ThemeProvider'
import { type Drag, Grid, Peek, Scrubber, Settings } from './Controls'
import { Pager } from './Pager'
import { useComicPrefs } from './prefs'
import { Strip, type StripHandle } from './Strip'

const SETTLE = Easing.bezier(0.16, 1, 0.3, 1)
const BACKDROPS = { theme: undefined, black: '#000000', white: '#ffffff' }

/** `from`, a page counted from 1, opens it there rather than where it was left. */
export function ComicReader({ book, doc, from }: { book: BookDetail; doc: BookDocument; from?: number }) {
  const api = useApi()
  const qc = useQueryClient()
  const router = useRouter()
  const connection = useConnection()
  const insets = useSafeAreaInsets()
  const { tokens } = useTheme()
  const [size, setSize] = useState({ w: 0, h: 0 })
  const wide = size.w >= 600 && size.w > size.h * 1.15
  const pages = useMemo(() => pagesOf(doc), [doc])
  const { prefs, look, change, restyle } = useComicPrefs(book, doc)
  const strip = prefs.layout === 'strip'
  const rtl = prefs.rtl && !strip
  const views = useMemo(() => viewsOf(pages, prefs), [pages, prefs])
  const left = useRef(book.reading && !book.reading.finished ? pageAt(book.reading.position, pages.length) : 0)
  const [page, setPage] = useState(() => (from ? pageAt(from - 1, pages.length) : left.current))
  // Past the last page, or (in a strip) at the bottom of it.
  const [ended, setEnded] = useState(false)
  const view = viewOf(views, page)
  const at = ended && !strip ? views.length : view
  const scroller = useRef<StripHandle>(null)
  const [bars, setBars] = useState(true)
  const [sheet, setSheet] = useState<'settings' | 'chapters' | 'pages' | null>(null)
  const url = useCallback((p: ComicPage) => fileUrl(book.files, p.src), [book.files])

  const { data: library } = useQuery({ ...booksQuery(api, book.library), enabled: !!book.series })
  const next = library ? nextInSeries<BookCard>(book, library) : null
  const editions = library ? editionsOf<BookCard>(book, library) : []
  const toEdition = (id: number) => {
    if (id !== book.id) router.replace(`/read/${id}?page=${page + 1}` as Href)
  }

  const saver = useMemo(
    () =>
      createProgressSaver(async (position, at) => {
        const r = await api.request(SaveReading, { id: book.id, position, at })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [api, book.id, qc],
  )
  useEffect(() => saver.known(left.current), [saver])
  const position = strip ? (ended ? doc.length : page) : positionAt(views, view, doc.length)
  useEffect(() => saver.update(position), [saver, position])
  useEffect(() => {
    const sub = AppState.addEventListener('change', (s) => s !== 'active' && saver.flush())
    return () => {
      sub.remove()
      saver.flush()
    }
  }, [saver])

  const topShown = bars || (ended && !strip)
  useEffect(() => void setImmersive(!topShown), [topShown])
  useEffect(() => {
    void setOrientation('free')
    return () => {
      void setImmersive(false)
      void setOrientation('default')
    }
  }, [])

  // Fetches the pages past the ones laid out before they're turned to.
  useEffect(() => {
    if (strip || !connection) return
    const soon = [2, 3].flatMap((n) => views[view + n] ?? [])
    if (soon.length) void Image.prefetch(soon.map((i) => resolve(connection.origin, url(pages[i]))), { headers: authHeaders(connection.token), cachePolicy: 'disk' })
  }, [strip, views, view, pages, url, connection])

  const goToPage = useCallback((p: number) => {
    setEnded(false)
    setPage(p)
    scroller.current?.go(p)
  }, [])
  const go = useCallback(
    (to: number) => {
      if (to >= views.length) {
        if (!strip) setEnded(true)
      } else goToPage(views[Math.max(0, to)][0])
    },
    [views, strip, goToPage],
  )

  const chapter = chapterAt(doc.chapters, page)
  const label = pageLabel(strip ? [page] : views[view])
  const end = <End book={book} next={next} onAgain={() => goToPage(0)} />
  const toggle = () => setBars((on) => !on)
  const subtitle = chapter?.title ?? book.authors.join(', ')
  const numbers = [label, String(pages.length)]
  const turned = size.w > size.h

  return (
    <GlassScope>
      <BlurArea
        style={{ flex: 1, backgroundColor: BACKDROPS[look.backdrop] ?? tokens.canvas }}
        onLayout={(e) => {
          const { width: w, height: h } = e.nativeEvent.layout
          setSize({ w, h })
        }}
      >
        {size.w > 0 &&
          (strip ? (
            <Strip
              ref={scroller}
              pages={pages}
              start={page}
              size={size}
              url={url}
              end={end}
              onPage={(p, done) => {
                setPage(p)
                setEnded(done)
              }}
              onTap={toggle}
              onScrolled={(way) => setBars(way < 0)}
            />
          ) : (
            <Pager pages={pages} views={views} at={at} size={size} url={url} rtl={rtl} fit={look.fit} end={end} onGo={go} onTap={toggle} onTurned={() => setBars(false)} />
          ))}
      </BlurArea>

      <Bar key={`top-${turned}`} shown={topShown} edge="top" inset={insets.top} sides={insets}>
        <View className="h-14 flex-row items-center gap-2 px-2">
          <IconButton label="Back" size={40} onPress={() => router.back()}>
            <ArrowLeft size={22} color={tokens.ink} />
          </IconButton>
          <View className="flex-1">
            <Text className="font-sans text-[15px] font-semibold text-ink" numberOfLines={1}>
              {book.title}
            </Text>
            {subtitle !== '' && (
              <Text className="font-sans text-xs text-ink-2" numberOfLines={1}>
                {subtitle}
              </Text>
            )}
          </View>
          {doc.chapters.length > 0 && (
            <IconButton label="Contents" size={40} onPress={() => setSheet('chapters')}>
              <List size={20} color={tokens.ink} />
            </IconButton>
          )}
          <IconButton label="Pages" size={40} onPress={() => setSheet('pages')}>
            <LayoutGrid size={20} color={tokens.ink} />
          </IconButton>
          <IconButton label="Reading settings" size={40} onPress={() => setSheet('settings')}>
            <SlidersHorizontal size={20} color={tokens.ink} />
          </IconButton>
        </View>
      </Bar>

      <BottomBar
        turned={turned}
        shown={bars}
        inset={insets.bottom}
        sides={insets}
        numbers={numbers}
        pages={pages}
        views={views}
        at={at}
        chapters={doc.chapters}
        url={url}
        rtl={rtl}
        room={size.w}
        onGo={go}
      />

      <Sheet open={sheet === 'settings'} onClose={() => setSheet(null)}>
        <ScrollView style={{ maxHeight: size.h * 0.8 }} showsVerticalScrollIndicator={false}>
          <Settings prefs={prefs} look={look} wide={wide} editions={editions} current={book.id} onEdition={toEdition} onPrefs={change} onLook={restyle} />
        </ScrollView>
      </Sheet>
      <Sheet open={sheet === 'chapters'} onClose={() => setSheet(null)}>
        <ScrollView style={{ maxHeight: size.h * 0.6 }} contentContainerStyle={{ paddingBottom: 12 }}>
          {doc.chapters.map((c, i) => {
            const here = c === chapter
            return (
              <Pressable
                key={i}
                onPress={() => {
                  setSheet(null)
                  goToPage(c.block)
                }}
                className={`flex-row items-baseline gap-3 rounded-xl px-3 py-2.5 ${here ? 'bg-press' : ''}`}
              >
                <Text className={`font-sans flex-1 text-[15px] ${here ? 'font-medium text-ink' : 'text-ink-2'}`} numberOfLines={2}>
                  {c.title}
                </Text>
                <Text className="font-sans text-xs text-ink-3">p. {c.block + 1}</Text>
              </Pressable>
            )
          })}
        </ScrollView>
      </Sheet>
      <Sheet open={sheet === 'pages'} onClose={() => setSheet(null)} inset={16}>
        <Grid
          pages={pages}
          chapters={doc.chapters}
          url={url}
          current={strip ? [page] : (views[view] ?? [])}
          rtl={rtl}
          onPick={(p) => {
            setSheet(null)
            goToPage(p)
          }}
        />
      </Sheet>
    </GlassScope>
  )
}

function BottomBar({
  turned,
  shown,
  inset,
  sides,
  numbers,
  pages,
  views,
  at,
  chapters,
  url,
  rtl,
  room,
  onGo,
}: {
  turned: boolean
  shown: boolean
  inset: number
  sides: { left: number; right: number }
  numbers: string[]
  pages: ComicPage[]
  views: number[][]
  at: number
  chapters: BookDocument['chapters']
  url: (p: ComicPage) => string
  rtl: boolean
  room: number
  onGo: (view: number) => void
}) {
  const [drag, setDrag] = useState<Drag | null>(null)
  return (
    <>
      <Bar key={`bottom-${turned}`} shown={shown} edge="bottom" inset={inset} sides={sides}>
        <View className="h-14 flex-row items-center gap-4 px-4">
          <Count>{numbers[rtl ? 1 : 0]}</Count>
          <Scrubber pages={pages} views={views} at={at} chapters={chapters} rtl={rtl} drag={drag} onDrag={setDrag} onGo={onGo} />
          <Count>{numbers[rtl ? 0 : 1]}</Count>
        </View>
      </Bar>
      {drag && <Peek drag={drag} pages={pages} views={views} chapters={chapters} url={url} rtl={rtl} room={room} bottom={inset + 68} />}
    </>
  )
}

function Count({ children }: { children: string }) {
  return (
    <Text className="font-sans text-xs text-ink-2" style={{ fontVariant: ['tabular-nums'], minWidth: 24, textAlign: 'center' }}>
      {children}
    </Text>
  )
}

/** A bar along the top or bottom, which slides off it once it isn't `shown`. */
function Bar({ shown, edge, inset, sides, children }: { shown: boolean; edge: 'top' | 'bottom'; inset: number; sides: { left: number; right: number }; children: ReactNode }) {
  const { tokens } = useTheme()
  const reduced = useReducedMotion()
  const on = useSharedValue(shown ? 1 : 0)
  useEffect(() => {
    on.value = reduced ? (shown ? 1 : 0) : withTiming(shown ? 1 : 0, { duration: 240, easing: SETTLE })
  }, [shown, reduced, on])
  const top = edge === 'top'
  const style = useAnimatedStyle(() => ({ opacity: on.value, transform: [{ translateY: (1 - on.value) * (top ? -24 : 24) }] }))
  // The bars' height stays as the system's own bars come and go (and is worked out again once the phone's turned).
  const kept = useRef(inset)
  kept.current = Math.max(kept.current, inset)
  return (
    <Animated.View pointerEvents={shown ? 'box-none' : 'none'} style={[{ position: 'absolute', left: 0, right: 0, [edge]: 0 }, style]}>
      <Glass bar overPages style={{ [top ? 'paddingTop' : 'paddingBottom']: kept.current, paddingLeft: sides.left, paddingRight: sides.right, [top ? 'borderBottomWidth' : 'borderTopWidth']: 1, borderColor: tokens.line }}>
        {children}
      </Glass>
    </Animated.View>
  )
}

/** What comes after the last page: the next in the series, when there's one. */
function End({ book, next, onAgain }: { book: BookDetail; next: BookCard | null; onAgain: () => void }) {
  const router = useRouter()
  const { tokens } = useTheme()
  const shown = next ?? book
  return (
    <View style={{ width: 400, maxWidth: '92%' }}>
      <Panel radius={20} className="p-5">
        <View className="flex-row items-center gap-4">
          <Squircle radius={8} edge className="bg-raised" style={{ width: 120, aspectRatio: 2 / 3 }}>
            <BookCover book={shown} width={120} />
          </Squircle>
          <View className="flex-1">
            <Text className="font-sans text-sm text-ink-3">{next ? 'Up next' : 'The end'}</Text>
            <Text className="font-sans mt-1.5 text-lg font-semibold text-ink" numberOfLines={4}>
              {shown.title}
            </Text>
            {next && <Text className="font-sans mt-1.5 text-sm text-ink-3">{next.length} pages</Text>}
          </View>
        </View>
        <View className="mt-5 gap-2">
          {next && (
            <Button variant="primary" size="lg" onPress={() => router.replace(`/read/${next.id}` as Href)} icon={<BookOpen size={18} color={tokens['on-accent']} />}>
              Read on
            </Button>
          )}
          <Button size="lg" onPress={onAgain} icon={<RotateCcw size={16} color={tokens.ink} />}>
            Start over
          </Button>
        </View>
      </Panel>
    </View>
  )
}
