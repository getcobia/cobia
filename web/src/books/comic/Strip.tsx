// SPDX-License-Identifier: AGPL-3.0-or-later
// The pages one under another, as webtoons are drawn.

import { type ReactNode, type Ref, useEffect, useImperativeHandle, useLayoutEffect, useRef } from 'react'
import type { ComicPage } from '@cobia/shared/comics'
import { PageImage, useAspects } from './Page'
import { STRIP_WIDTHS, type StripWidth } from './prefs'

export type StripHandle = { go: (page: number) => void; scroll: (by: 1 | -1) => void }

/** Where on the screen the page being read is, from its top. */
const LINE = 0.35

export function Strip({
  ref,
  pages,
  start,
  url,
  width,
  end,
  onPage,
  onTap,
}: {
  ref: Ref<StripHandle>
  pages: ComicPage[]
  start: number
  url: (p: ComicPage) => string
  width: StripWidth
  end: ReactNode
  /** The page being read, and whether the last one's bottom has been reached. */
  onPage: (page: number, done: boolean) => void
  onTap: () => void
}) {
  const scroller = useRef<HTMLDivElement>(null)
  const column = useRef<HTMLDivElement>(null)
  const { aspect, learn } = useAspects(pages)
  // Where it's read to, as a page and how far down it: kept in place when the pages change size.
  const here = useRef({ page: start, into: 0 })
  const anchor = useRef<{ page: number; top: number } | null>(null)
  const report = useRef(onPage)
  report.current = onPage

  const place = () => {
    const el = scroller.current
    const page = column.current?.children[here.current.page] as HTMLElement | undefined
    if (el && page) el.scrollTop = page.offsetTop + here.current.into * page.offsetHeight - (here.current.into > 0 ? el.clientHeight * LINE : 0)
  }
  const placeRef = useRef(place)
  placeRef.current = place

  useImperativeHandle(ref, () => ({
    go: (page) => {
      here.current = { page, into: 0 }
      place()
    },
    scroll: (by) => scroller.current?.scrollBy({ top: by * scroller.current.clientHeight * 0.85, behavior: 'smooth' }),
  }))

  useLayoutEffect(() => {
    const a = anchor.current
    if (!a) return
    anchor.current = null
    const el = scroller.current
    const page = column.current?.children[a.page] as HTMLElement | undefined
    if (el && page) el.scrollTop += page.offsetTop - a.top
  })
  useLayoutEffect(() => placeRef.current(), [width])
  useEffect(() => {
    const el = scroller.current
    if (!el) return
    el.focus({ preventScroll: true })
    let was = el.clientWidth
    const ro = new ResizeObserver(() => {
      if (el.clientWidth !== was) placeRef.current()
      was = el.clientWidth
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  useEffect(() => {
    const el = scroller.current
    if (!el) return
    let frame = 0
    const onScroll = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const kids = column.current?.children
        if (!kids?.length) return
        const top = el.scrollTop
        const line = top + (top < el.clientHeight * LINE ? top : el.clientHeight * LINE)
        let lo = 0
        let hi = pages.length - 1
        while (lo < hi) {
          const mid = (lo + hi + 1) >> 1
          if ((kids[mid] as HTMLElement).offsetTop <= line) lo = mid
          else hi = mid - 1
        }
        const page = kids[lo] as HTMLElement
        here.current = { page: lo, into: Math.max(0, Math.min(1, (line - page.offsetTop) / Math.max(1, page.offsetHeight))) }
        const bottom = kids[pages.length - 1] as HTMLElement
        report.current(lo, top + el.clientHeight >= bottom.offsetTop + bottom.offsetHeight - 8)
      })
    }
    onScroll()
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      cancelAnimationFrame(frame)
      el.removeEventListener('scroll', onScroll)
    }
  }, [pages.length])

  return (
    <div ref={scroller} tabIndex={-1} className="absolute inset-0 overflow-y-auto overscroll-contain outline-none" onClick={(e) => !(e.target as Element).closest('button, a') && onTap()}>
      <div ref={column} className="relative mx-auto" style={{ width: `min(100%, ${STRIP_WIDTHS[width]})` }}>
        {pages.map((p, i) => (
          <PageImage
            key={i}
            src={url(p)}
            number={i + 1}
            lazy
            className="w-full"
            style={{ aspectRatio: aspect(i) }}
            onAspect={(a) => {
              if (p.w || Math.abs(aspect(i) - a) < 0.005) return
              if (i < here.current.page && !anchor.current) {
                const page = column.current?.children[here.current.page] as HTMLElement | undefined
                if (page) anchor.current = { page: here.current.page, top: page.offsetTop }
              }
              learn(i, a)
            }}
          />
        ))}
      </div>
      <div className="grid min-h-[60vh] place-items-center p-6 pb-32">{end}</div>
    </div>
  )
}
