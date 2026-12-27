// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics and manga: a page at a time, two facing pages as they were printed,
// or one long strip. Where it's read to is kept in pages
// (packages/shared/src/comics.ts), so another screen, or the apps, open on
// the same one.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { ChevronLeft, LayoutGrid, Maximize, Minimize } from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { type BookDocument, chapterAt, createProgressSaver, editionsOf, fileUrl, nextInSeries } from '@cobia/shared/books'
import { type ComicPage, pageAt, pageLabel, pagesOf, positionAt, viewOf, viewsOf } from '@cobia/shared/comics'
import { Link } from '../../components/Link'
import { Empty, Page } from '../../components/Page'
import { Button, IconButton, Spinner } from '../../components/ui'
import { request } from '../../lib/api'
import { type BookCard, type BookDetail, BooksQuery, SaveReading, contentQuery, patchReading } from '../api'
import { Contents } from '../Contents'
import { setFocus } from '../focus'
import { Dock, Settings } from './Controls'
import { End } from './End'
import { Grid } from './Grid'
import { Pager, type PagerHandle } from './Pager'
import { useComicPrefs } from './prefs'
import { Strip, type StripHandle } from './Strip'

const BACKDROPS = { theme: undefined, black: '#000000', white: '#ffffff' }

/** Views past the ones laid out whose pages are fetched before they're turned to. */
const AHEAD = [3, 4]

/** `page`, counted from 1, opens it there rather than where it was left. */
export function ComicReader({ book, page }: { book: BookDetail; page?: number }) {
  const { data: doc, error, refetch, isFetching } = useQuery(contentQuery(book.content))
  // The shell steps aside, as it does for the text reader's focus mode.
  useEffect(() => {
    setFocus(!error)
    return () => setFocus(false)
  }, [error])
  if (error)
    return (
      <Page>
        <Empty title="This comic can't be opened">
          <p className="mb-4">{(error as Error).message}</p>
          <Button disabled={isFetching} onClick={() => void refetch()}>
            Try again
          </Button>
        </Empty>
      </Page>
    )
  return (
    <div className="fixed inset-0 z-30 bg-canvas text-ink">
      {doc ? (
        <Comic book={book} doc={doc} from={page} />
      ) : (
        <div className="grid h-full place-items-center text-ink-3">
          <Spinner />
        </div>
      )}
    </div>
  )
}

function Comic({ book, doc, from }: { book: BookDetail; doc: BookDocument; from?: number }) {
  const qc = useQueryClient()
  const pages = useMemo(() => pagesOf(doc), [doc])
  const { prefs, look, change, restyle } = useComicPrefs(book, doc)
  const strip = prefs.layout === 'strip'
  const rtl = prefs.rtl && !strip
  const views = useMemo(() => viewsOf(pages, prefs), [pages, prefs])
  const left = useRef(book.reading && !book.reading.finished ? pageAt(book.reading.position, pages.length) : 0)
  const [page, setPage] = useState(() => (from ? pageAt(from - 1, pages.length) : left.current))
  // Past the last page, or (in a strip) at the bottom of it.
  const [ended, setEnded] = useState(false)
  // Reloading goes back to where it's been read to since.
  const navigate = useNavigate()
  useEffect(() => {
    if (from) void navigate({ to: '/read/$id', params: { id: String(book.id) }, search: {}, replace: true })
  }, [from, navigate, book.id])
  const view = viewOf(views, page)
  const at = ended && !strip ? views.length : view
  const pager = useRef<PagerHandle>(null)
  const scroller = useRef<StripHandle>(null)
  const url = useCallback((p: ComicPage) => fileUrl(book.files, p.src), [book.files])

  const saver = useMemo(
    () =>
      createProgressSaver(async (position, at) => {
        const r = await request(SaveReading, { id: book.id, position, at })
        patchReading(qc, book.id, r.saveReading.reading ?? null)
        void qc.invalidateQueries({ queryKey: ['books', 'home'] })
      }),
    [book.id, qc],
  )
  useEffect(() => saver.known(left.current), [saver])
  const position = strip ? (ended ? doc.length : page) : positionAt(views, view, doc.length)
  useEffect(() => saver.update(position), [saver, position])
  useEffect(() => {
    const leave = () => saver.flush()
    const hidden = () => document.visibilityState === 'hidden' && saver.flush()
    window.addEventListener('pagehide', leave)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', leave)
      document.removeEventListener('visibilitychange', hidden)
      saver.flush()
    }
  }, [saver])

  const { data: library } = useQuery({
    queryKey: ['books', 'library', book.library],
    queryFn: async () => (await request(BooksQuery, { library: book.library })).books,
    enabled: !!book.series,
  })
  const next = library ? nextInSeries<BookCard>(book, library) : null
  const editions = library ? editionsOf<BookCard>(book, library) : []

  const goToPage = useCallback(
    (p: number) => {
      setEnded(false)
      setPage(p)
      scroller.current?.go(p)
    },
    [],
  )
  const go = useCallback(
    (to: number) => {
      if (views.length === 0) return
      if (to >= views.length) {
        if (!strip) setEnded(true)
      } else goToPage(views[Math.max(0, to)][0])
    },
    [views, strip, goToPage],
  )
  const toEdition = (id: number) => {
    if (id !== book.id) void navigate({ to: '/read/$id', params: { id: String(id) }, search: { page: page + 1 }, replace: true })
  }
  const forward = useCallback(() => go(at + 1), [go, at])
  const back = useCallback(() => go(at - 1), [go, at])

  useEffect(() => {
    if (strip) return
    const soon = AHEAD.flatMap((n) => views[view + n] ?? []).map((i) => {
      const img = new Image()
      img.src = url(pages[i])
      return img
    })
    return () => soon.forEach((img) => (img.src = ''))
  }, [strip, views, view, pages, url])

  // The bars go once the mouse has been still a while, and come and go with a tap.
  const [bars, setBars] = useState(true)
  const [open, setOpen] = useState(false)
  const [grid, setGrid] = useState(false)
  const held = useRef(false)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const wake = useCallback((stay = false) => {
    setBars(true)
    clearTimeout(timer.current)
    if (!stay) timer.current = setTimeout(() => !held.current && setBars(false), 2600)
  }, [])
  const rest = useCallback(() => {
    clearTimeout(timer.current)
    setBars(false)
  }, [])
  useEffect(() => {
    wake()
    return () => clearTimeout(timer.current)
  }, [wake])
  const shown = bars || open || ended
  const toggle = () => (bars ? rest() : wake(true))
  const hold = {
    onPointerEnter: () => {
      held.current = true
    },
    onPointerLeave: () => {
      held.current = false
      wake()
    },
  }

  const [fullscreen, setFullscreen] = useState(!!document.fullscreenElement)
  useEffect(() => {
    const onChange = () => setFullscreen(!!document.fullscreenElement)
    document.addEventListener('fullscreenchange', onChange)
    return () => {
      document.removeEventListener('fullscreenchange', onChange)
      if (document.fullscreenElement) void document.exitFullscreen()
    }
  }, [])
  const toggleFullscreen = () => void (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen?.())

  const onKey = useRef<(e: KeyboardEvent) => void>(() => {})
  onKey.current = (e) => {
    const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement
    if (typing || open || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[role="dialog"]')) return
    const [leftward, rightward] = rtl ? [forward, back] : [back, forward]
    const down = () => (strip ? scroller.current?.scroll(1) : pager.current?.scroll(1) || forward())
    const up = () => (strip ? scroller.current?.scroll(-1) : pager.current?.scroll(-1) || back())
    const keys: Record<string, (() => unknown) | undefined> = {
      ArrowLeft: leftward,
      ArrowRight: rightward,
      ArrowDown: strip ? undefined : down,
      ArrowUp: strip ? undefined : up,
      PageDown: down,
      PageUp: up,
      ' ': e.shiftKey ? up : down,
      Home: () => go(0),
      End: () => go(views.length - 1),
      '+': () => pager.current?.zoom(1),
      '=': () => pager.current?.zoom(1),
      '-': () => pager.current?.zoom(-1),
      '0': () => pager.current?.zoom(0),
      f: toggleFullscreen,
      p: () => setGrid(true),
      Escape: pager.current?.zoomed() ? () => pager.current?.zoom(0) : ended && !strip ? back : undefined,
    }
    // A focused button takes Space for itself.
    if (e.key === ' ' && e.target instanceof HTMLElement && e.target.closest('button, a')) return
    const act = keys[e.key]
    if (!act) return
    e.preventDefault()
    act()
  }
  useEffect(() => {
    const listen = (e: KeyboardEvent) => onKey.current(e)
    window.addEventListener('keydown', listen)
    return () => window.removeEventListener('keydown', listen)
  }, [])

  const chapter = chapterAt(doc.chapters, page)
  const label = pageLabel(strip ? [page] : views[view])
  const end = <End book={book} next={next} onAgain={() => goToPage(0)} />

  return (
    <div
      className={`absolute inset-0 overflow-hidden ${shown ? '' : 'cursor-none'}`}
      style={{ background: BACKDROPS[look.backdrop] }}
      onPointerMove={(e) => e.pointerType === 'mouse' && wake()}
    >
      {strip ? (
        <Strip
          ref={scroller}
          pages={pages}
          start={page}
          url={url}
          width={look.width}
          end={end}
          onPage={(p, done) => {
            setPage(p)
            setEnded(done)
          }}
          onTap={toggle}
        />
      ) : (
        <Pager ref={pager} pages={pages} views={views} at={at} url={url} rtl={rtl} fit={look.fit} end={end} onGo={go} onTap={toggle} onTouchTurn={rest} />
      )}

      {/* A press beside an open menu puts it away, and doesn't turn the page as well. */}
      {open && <div className="absolute inset-0 z-10" />}

      <div
        {...hold}
        className={`absolute inset-x-0 top-0 z-20 material-bar over-pages border-b border-line bg-canvas/95 pt-[env(safe-area-inset-top)] backdrop-blur-xl transition-[translate,opacity] duration-300 ${shown ? '' : 'pointer-events-none -translate-y-full opacity-0'}`}
      >
        <div className="flex h-12 items-center gap-1 px-3">
          <Link to="/book/$id" params={{ id: String(book.id) }} aria-label="Back to the book" className="grid size-8 shrink-0 place-items-center rounded-lg text-ink-2 transition-colors hover:bg-hover hover:text-ink">
            <ChevronLeft className="size-5" />
          </Link>
          <div className="min-w-0 flex-1 px-1.5">
            <p className="truncate text-[13px] font-medium">{book.title}</p>
            <p className="truncate text-xs text-ink-2">{chapter?.title ?? book.authors.join(', ')}</p>
          </div>
          <span className="px-2 text-xs whitespace-nowrap text-ink-2 tabular">
            {label} / {pages.length}
          </span>
          {doc.chapters.length > 0 && <Contents chapters={doc.chapters} position={page} note={(c) => `p. ${c.block + 1}`} onJump={goToPage} onOpenChange={setOpen} />}
          <IconButton label="Pages (P)" onClick={() => setGrid(true)}>
            <LayoutGrid className="size-4.5" />
          </IconButton>
          <Settings
            prefs={prefs}
            look={look}
            editions={editions}
            current={book.id}
            onEdition={toEdition}
            onPrefs={(by) => {
              if (strip && by.layout && by.layout !== 'strip') setEnded(false)
              change(by)
            }}
            onLook={restyle}
            onOpenChange={setOpen}
          />
          <IconButton label={fullscreen ? 'Leave full screen (F)' : 'Full screen (F)'} onClick={toggleFullscreen} className="max-sm:hidden">
            {fullscreen ? <Minimize className="size-4.5" /> : <Maximize className="size-4.5" />}
          </IconButton>
        </div>
      </div>

      <div
        {...hold}
        className={`absolute bottom-[calc(1.25rem+env(safe-area-inset-bottom))] left-1/2 z-20 -translate-x-1/2 transition-[translate,opacity] duration-300 ${bars || open ? '' : 'pointer-events-none translate-y-6 opacity-0'}`}
      >
        <Dock
          pages={pages}
          views={views}
          at={at}
          chapters={doc.chapters}
          url={url}
          rtl={rtl}
          onGo={go}
          onLeft={rtl ? forward : back}
          onRight={rtl ? back : forward}
          noLeft={rtl ? at >= (strip ? views.length - 1 : views.length) : at === 0}
          noRight={rtl ? at === 0 : at >= (strip ? views.length - 1 : views.length)}
        />
      </div>

      {grid && (
        <Grid
          pages={pages}
          chapters={doc.chapters}
          url={url}
          current={strip ? [page] : (views[view] ?? [])}
          rtl={rtl}
          onPick={(p) => {
            setGrid(false)
            goToPage(p)
          }}
          onClose={() => setGrid(false)}
        />
      )}
    </div>
  )
}
