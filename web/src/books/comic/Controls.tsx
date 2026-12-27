// SPDX-License-Identifier: AGPL-3.0-or-later
// What's over the pages: the scrubber in its dock, and the reading settings.

import { ChevronLeft, ChevronRight, SlidersHorizontal } from 'lucide-react'
import { type CSSProperties, type ReactNode, useRef, useState } from 'react'
import { type Chapter, chapterAt } from '@cobia/shared/books'
import { type ComicPage, type ComicPrefs, alongOf, aspectOf, pageLabel, smallPage, viewAlong, viewOf } from '@cobia/shared/comics'
import { language } from '@cobia/shared/format'
import { IconButton, Panel, Popover, Segmented, Select, Toggle } from '../../components/ui'
import type { ComicLook } from './prefs'
import type { BookCard } from '../api'

/** A page `width` CSS pixels wide, for where it's shown small. */
export const thumb = (url: string, width: number) => smallPage(url, width * Math.min(devicePixelRatio || 1, 2))

type Scrub = {
  pages: ComicPage[]
  views: number[][]
  at: number
  chapters: Chapter[]
  url: (p: ComicPage) => string
  rtl: boolean
  onGo: (view: number) => void
}

/** Where in the comic a view is: press or drag along it, or rest on it for a look at the pages there. */
function Scrubber({ pages, views, at, chapters, url, rtl, onGo }: Scrub) {
  const bar = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<number | null>(null)
  const [hover, setHover] = useState<number | null>(null)
  const viewUnder = (x: number) => {
    const r = bar.current!.getBoundingClientRect()
    return viewAlong((x - r.left) / r.width, views.length, rtl)
  }
  const along = (view: number) => `${alongOf(view, views.length, rtl) * 100}%`
  const shown = drag ?? Math.min(at, views.length - 1)
  const peek = drag ?? hover
  const looked = peek === null ? undefined : views[peek]
  const chapter = looked && chapterAt(chapters, looked[0])
  return (
    <div
      ref={bar}
      role="slider"
      tabIndex={0}
      aria-label="Page"
      aria-valuemin={1}
      aria-valuemax={pages.length}
      aria-valuenow={(views[shown]?.[0] ?? 0) + 1}
      aria-valuetext={`Page ${pageLabel(views[shown])} of ${pages.length}`}
      className="group relative flex h-9 min-w-0 flex-1 touch-none items-center rounded-full outline-none"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        setDrag(viewUnder(e.clientX))
      }}
      onPointerMove={(e) => {
        if (drag !== null) setDrag(viewUnder(e.clientX))
        else if (e.pointerType === 'mouse') setHover(viewUnder(e.clientX))
      }}
      onPointerLeave={() => setHover(null)}
      onPointerUp={(e) => {
        if (drag !== null) onGo(viewUnder(e.clientX))
        setDrag(null)
        setHover(null)
      }}
      onPointerCancel={() => setDrag(null)}
    >
      <div className={`relative w-full overflow-hidden rounded-full bg-ink/15 transition-[height] duration-200 ${drag !== null ? 'h-2' : 'h-1 group-hover:h-1.5'}`}>
        <div className="absolute inset-y-0 rounded-full bg-ink" style={{ [rtl ? 'right' : 'left']: 0, width: `${alongOf(shown, views.length, false) * 100}%` }} />
        {chapters.map((c) => c.block > 0 && <div key={c.block} className="absolute inset-y-0 w-0.5 -translate-x-1/2 bg-float" style={{ left: along(viewOf(views, c.block)) }} />)}
      </div>
      <div
        className={`pointer-events-none absolute size-3 -translate-x-1/2 rounded-full bg-ink shadow transition-[scale] duration-150 group-focus-visible:ring-2 group-focus-visible:ring-focus group-focus-visible:ring-offset-2 group-focus-visible:ring-offset-float ${drag !== null ? 'scale-125' : ''}`}
        style={{ left: along(shown) }}
      />
      {looked && (
        <div className="pointer-events-none absolute bottom-full mb-4 w-max -translate-x-1/2 animate-[fade_120ms_ease-out]" style={{ left: `clamp(3.5rem, ${along(peek!)}, calc(100% - 3.5rem))` }}>
          <Panel radius={12} className="over-pages p-1.5">
            <div className={`flex h-40 justify-center overflow-hidden rounded-md ${rtl ? 'flex-row-reverse' : ''}`}>
              {looked.map((i) => (
                <img key={i} src={thumb(url(pages[i]), 128)} alt="" className="h-full max-w-72 bg-raised object-contain" style={{ aspectRatio: Math.max(0.3, aspectOf(pages[i])) }} />
              ))}
            </div>
            <p className="mt-1.5 px-1 text-center text-xs text-ink tabular">{pageLabel(looked)}</p>
            {chapter && <p className="mx-auto max-w-44 truncate px-1 text-center text-2xs text-ink-2">{chapter.title}</p>}
          </Panel>
        </div>
      )}
    </div>
  )
}

/** The dock the scrubber floats in, with a button to turn the page either way. */
export function Dock({ onLeft, onRight, noLeft, noRight, ...scrub }: Scrub & { onLeft: () => void; onRight: () => void; noLeft: boolean; noRight: boolean }) {
  const [left, right] = scrub.rtl ? ['Next page', 'Previous page'] : ['Previous page', 'Next page']
  return (
    <div className="lift w-[min(42rem,calc(100vw-1.5rem))]" style={{ '--lift-radius': '26px' } as CSSProperties}>
      <div className="over-pages material flex h-13 items-center gap-2 rounded-[26px] bg-float px-2.5 ring-1 ring-line-strong">
        <IconButton label={left} onClick={onLeft} disabled={noLeft} className="disabled:pointer-events-none disabled:opacity-40">
          <ChevronLeft className="size-5" />
        </IconButton>
        <Scrubber {...scrub} />
        <IconButton label={right} onClick={onRight} disabled={noRight} className="disabled:pointer-events-none disabled:opacity-40">
          <ChevronRight className="size-5" />
        </IconButton>
      </div>
    </div>
  )
}

function Setting({ label, children }: { label: string; children: ReactNode }) {
  return (
    <fieldset>
      <legend className="mb-1">{label}</legend>
      {children}
    </fieldset>
  )
}

export function Settings({
  prefs,
  look,
  editions,
  current,
  onPrefs,
  onLook,
  onEdition,
  onOpenChange,
}: {
  prefs: ComicPrefs
  look: ComicLook
  /** It in each language there is, when there's more than one, and which this is. */
  editions: BookCard[]
  current: number
  onEdition: (id: number) => void
  onPrefs: (by: Partial<ComicPrefs>) => void
  onLook: (by: Partial<ComicLook>) => void
  onOpenChange: (open: boolean) => void
}) {
  return (
    <Popover
      align="end"
      portal
      onOpenChange={onOpenChange}
      trigger={({ toggle }) => (
        <IconButton label="Reading settings" onClick={toggle}>
          <SlidersHorizontal className="size-4.5" />
        </IconButton>
      )}
    >
      {() => (
        <Panel className="over-pages max-h-[75dvh] w-76 max-w-[calc(100vw-1.5rem)] space-y-3 overflow-y-auto p-3 text-sm">
          {editions.length > 1 && (
            <Setting label="Language">
              <Select value={String(current)} options={editions.map((b) => ({ value: String(b.id), label: language(b.language) ?? 'Unknown' }))} onChange={(id) => onEdition(Number(id))} />
            </Setting>
          )}
          <Setting label="Layout">
            <Segmented
              fill
              size="sm"
              value={prefs.layout}
              onChange={(layout) => onPrefs({ layout })}
              options={[
                { value: 'single', label: 'One page' },
                { value: 'double', label: 'Two pages' },
                { value: 'strip', label: 'Strip' },
              ]}
            />
          </Setting>
          {prefs.layout === 'strip' ? (
            <Setting label="Strip width">
              <Segmented
                fill
                size="sm"
                value={look.width}
                onChange={(width) => onLook({ width })}
                options={[
                  { value: 'narrow', label: 'Narrow' },
                  { value: 'normal', label: 'Normal' },
                  { value: 'wide', label: 'Wide' },
                  { value: 'full', label: 'Full' },
                ]}
              />
            </Setting>
          ) : (
            <>
              <Setting label="Direction">
                <Segmented
                  fill
                  size="sm"
                  value={prefs.rtl ? 'rtl' : 'ltr'}
                  onChange={(d) => onPrefs({ rtl: d === 'rtl' })}
                  options={[
                    { value: 'ltr', label: 'Left to right' },
                    { value: 'rtl', label: 'Right to left' },
                  ]}
                />
              </Setting>
              <Setting label="Fit to">
                <Segmented
                  fill
                  size="sm"
                  value={look.fit}
                  onChange={(fit) => onLook({ fit })}
                  options={[
                    { value: 'screen', label: 'Screen' },
                    { value: 'width', label: 'Width' },
                  ]}
                />
              </Setting>
            </>
          )}
          <Setting label="Background">
            <Segmented
              fill
              size="sm"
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
            <div className="flex items-center gap-3 border-t border-line pt-3">
              <div className="flex-1">
                <p>First page on its own</p>
                <p className="mt-0.5 text-xs text-ink-2">Change this if spreads don't line up.</p>
              </div>
              <Toggle checked={prefs.cover} onChange={(cover) => onPrefs({ cover })} label="First page on its own" />
            </div>
          )}
        </Panel>
      )}
    </Popover>
  )
}
