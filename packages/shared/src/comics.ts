// SPDX-License-Identifier: AGPL-3.0-or-later
// Comics and manga as every app shows them: books whose blocks are their
// pages, a picture each, with positions that count pages. Pages are shown one
// at a time, two side by side as they face each other in print, or one long
// strip. The desktop app has its own copy (desktop/app/src/books/comic/model.rs).

import type { BookDocument } from './books'

export type ComicPage = { src: string; w?: number; h?: number }

export type ComicLayout = 'single' | 'double' | 'strip'

/** How a comic is read, which each device keeps for its series. */
export type ComicPrefs = {
  layout: ComicLayout
  rtl: boolean
  /** The first page is on its own, so the ones after it pair up as they were printed. */
  cover: boolean
}

export function pagesOf(doc: BookDocument): ComicPage[] {
  return doc.blocks.flatMap((b) => (b.k === 'img' && b.src ? [{ src: b.src, w: b.w, h: b.h }] : []))
}

/** Width over height, or a printed page's when it isn't known. */
export function aspectOf(p: ComicPage): number {
  return p.w && p.h ? p.w / p.h : 0.7
}

/** Wider than it's tall: two pages printed as one, which is shown on its own. */
export function isWide(p: ComicPage): boolean {
  return aspectOf(p) > 1.15
}

/** Drawn to be scrolled through: a good part of its pages are far taller than paper is. */
export function isStrip(pages: ComicPage[]): boolean {
  return pages.filter((p) => aspectOf(p) < 0.45).length * 3 > pages.length
}

/** What suits a comic until someone chooses otherwise; `wide` is a screen with room for two pages. */
export function defaultPrefs(doc: BookDocument, pages: ComicPage[], wide: boolean): ComicPrefs {
  return { layout: isStrip(pages) ? 'strip' : wide ? 'double' : 'single', rtl: !!doc.rtl, cover: true }
}

/** What a comic's choices are kept under: its series, or itself when it's in none. */
export function prefsKey(book: { id: number; series?: string | null }): string {
  return book.series ? `comic.series.${book.series.toLowerCase()}` : `comic.book.${book.id}`
}

/** The pages as they're seen, one view at a time: each a page, or two that face each other. */
export function viewsOf(pages: ComicPage[], prefs: Pick<ComicPrefs, 'layout' | 'cover'>): number[][] {
  if (prefs.layout !== 'double') return pages.map((_, i) => [i])
  const out: number[][] = []
  let i = 0
  if (prefs.cover && pages.length) out.push([i++])
  while (i < pages.length) {
    if (isWide(pages[i]) || i + 1 >= pages.length || isWide(pages[i + 1])) out.push([i++])
    else {
      out.push([i, i + 1])
      i += 2
    }
  }
  return out
}

/** Which of `views` has page `page` in it. */
export function viewOf(views: number[][], page: number): number {
  let lo = 0
  let hi = views.length - 1
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1
    if (views[mid][0] <= page) lo = mid
    else hi = mid - 1
  }
  return Math.max(0, lo)
}

/** The position reading is at with `view` on screen: its first page, or the end once it's the last. */
export function positionAt(views: number[][], view: number, length: number): number {
  if (!views.length) return 0
  if (view >= views.length - 1) return length
  return views[Math.max(0, view)][0]
}

/** The page a saved position opens on: the end is the last page. */
export function pageAt(position: number, count: number): number {
  return Math.max(0, Math.min(count - 1, Math.floor(position)))
}

/** "12", or "12–13" for two pages side by side, counted from 1. */
export function pageLabel(view: number[] | undefined): string {
  if (!view?.length) return ''
  return view.length > 1 ? `${view[0] + 1}–${view[view.length - 1] + 1}` : String(view[0] + 1)
}

/** How far along a scrubber `view` is, from the left: it runs the way the book does. */
export function alongOf(view: number, count: number, rtl: boolean): number {
  const f = count > 1 ? Math.max(0, Math.min(1, view / (count - 1))) : 0
  return rtl ? 1 - f : f
}

/** The view a scrubber is at `along` it, from the left. */
export function viewAlong(along: number, count: number, rtl: boolean): number {
  const f = Math.max(0, Math.min(1, along))
  return Math.round((rtl ? 1 - f : f) * Math.max(0, count - 1))
}

/** Where a tap turns to: the sides turn the page that way, the middle shows or hides the bars. */
export function tapZone(x: number, width: number): 'left' | 'middle' | 'right' {
  const at = x / Math.max(1, width)
  return at < 0.3 ? 'left' : at > 0.7 ? 'right' : 'middle'
}

/** A page's address, `width` pixels wide instead of as it is (the server makes and keeps it). */
export function smallPage(url: string, width: number): string {
  return `${url}?size=${Math.round(width)}`
}
