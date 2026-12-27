// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import type { BookDocument } from './books'
import { currentOf, editionsOf, manyLanguages, nextInSeries, related } from './books'
import { type ComicPage, alongOf, aspectOf, defaultPrefs, pageAt, pageLabel, pagesOf, positionAt, prefsKey, previewsOf, tapZone, viewAlong, viewOf, viewsOf } from './comics'

const page = (w = 1000, h = 1500): ComicPage => ({ src: `${w}x${h}.jpg`, w, h })
const book = (pages: ComicPage[], strip?: boolean): BookDocument => ({ length: pages.length, chapters: [], strip, blocks: pages.map((p, at) => ({ k: 'img', at, ...p })) })
const double = (pages: ComicPage[], cover = true) => viewsOf(pages, { layout: 'double', cover })

test('pages are the document’s pictures', () => {
  const pages = [page(), { src: 'unknown.avif' }]
  expect(pagesOf(book(pages))).toEqual(pages)
  expect(aspectOf(pages[1])).toBe(0.7)
})

test('facing pages pair up after the cover, and wide ones stand alone', () => {
  const p = page()
  const wide = page(3000, 1500)
  expect(double([p, p, p, p, p])).toEqual([[0], [1, 2], [3, 4]])
  expect(double([p, p, p, p])).toEqual([[0], [1, 2], [3]])
  expect(double([p, p, p, p], false)).toEqual([[0, 1], [2, 3]])
  expect(double([p, p, wide, p, p])).toEqual([[0], [1], [2], [3, 4]])
  expect(double([wide, p, p])).toEqual([[0], [1, 2]])
  expect(double([])).toEqual([])
  expect(viewsOf([p, wide], { layout: 'single', cover: true })).toEqual([[0], [1]])
})

test('every page is in the view that has it', () => {
  const views = double([page(), page(), page(), page(3000, 1500), page(), page()])
  expect([0, 1, 2, 3, 4, 5].map((i) => viewOf(views, i))).toEqual([0, 1, 1, 2, 3, 3])
  expect(viewOf(views, 99)).toBe(3)
  expect(viewOf([], 3)).toBe(0)
})

test('a position is the first page seen, and the last view is the end', () => {
  const views = double(Array.from({ length: 5 }, () => page()))
  expect(positionAt(views, 0, 5)).toBe(0)
  expect(positionAt(views, 1, 5)).toBe(1)
  expect(positionAt(views, 2, 5)).toBe(5)
  expect(positionAt([], 0, 0)).toBe(0)
  expect(pageAt(5, 5)).toBe(4)
  expect(pageAt(1, 5)).toBe(1)
  expect(pageAt(3, 0)).toBe(0)
})

test('a scrubber runs the way the book does', () => {
  expect(alongOf(0, 11, false)).toBe(0)
  expect(alongOf(0, 11, true)).toBe(1)
  expect(alongOf(3, 11, true)).toBeCloseTo(0.7)
  for (const rtl of [true, false]) for (let v = 0; v < 11; v++) expect(viewAlong(alongOf(v, 11, rtl), 11, rtl)).toBe(v)
  expect(viewAlong(-3, 11, false)).toBe(0)
  expect(viewAlong(0.5, 1, true)).toBe(0)
  expect(alongOf(0, 1, false)).toBe(0)
})

test('webtoons open as a strip, and the rest a page at a time from left to right', () => {
  expect(defaultPrefs(book([page()], true))).toEqual({ layout: 'strip', rtl: false, cover: true })
  expect(defaultPrefs(book([page()]))).toEqual({ layout: 'single', rtl: false, cover: true })
})

test('choices are kept for a series', () => {
  expect(prefsKey({ id: 4, series: 'Paper Lanterns' })).toBe(prefsKey({ id: 9, series: 'paper lanterns' }))
  expect(prefsKey({ id: 4, series: null })).not.toBe(prefsKey({ id: 9 }))
})

test('previews start a little before the page read, and fill up at the end', () => {
  expect(previewsOf(0, 3)).toEqual([0, 1, 2])
  expect(previewsOf(9, 100, 4)).toEqual([7, 8, 9, 10])
  expect(previewsOf(99, 100, 4)).toEqual([96, 97, 98, 99])
  expect(previewsOf(0, 0)).toEqual([])
})

test('what else there is comes from the series, then the author, then the library', () => {
  const one = (id: number, series: string | null, author?: string) => ({ id, series, library: 'Comics', authors: author ? [author] : [] })
  const all = [one(1, 'Lanterns', 'Vale'), one(2, 'lanterns', 'Vale'), one(3, null, 'Vale'), one(4, null)]
  const ids = (id: number) => related(all[id - 1], all)?.books.map((b) => b.id)
  expect([ids(1), ids(3), ids(4)]).toEqual([[2], [1, 2], [1, 2, 3]])
  expect(related(all[3], all)?.title).toBe('More in Comics')
  expect(related(all[0], [all[0]])).toBeNull()
})

test('a series in two languages is read in one of them', () => {
  const one = (id: number, seriesIndex: number, language: string | null, finished = false) => ({ id, series: 'Lanterns', seriesIndex, language, format: 'CBZ', reading: finished ? { position: 9, finished, updatedAt: id } : null })
  const all = [one(1, 1, 'en-US', true), one(2, 1, 'ja'), one(3, 2, 'ja'), one(4, 2, 'en'), one(5, 3, 'ja')]
  const ids = (id: number) => editionsOf(all[id - 1], all).map((b) => b.id)
  expect([ids(1), ids(3), ids(5)]).toEqual([[1, 2], [4, 3], []])
  expect([nextInSeries(all[0], all)?.id, nextInSeries(all[1], all)?.id, nextInSeries(all[3], all)?.id]).toEqual([4, 3, 5])
  expect(currentOf([all[0], all[1], all[3]]).id).toBe(4)
  expect([manyLanguages(all), manyLanguages([all[1], all[2]])]).toEqual([true, false])
})

test('labels and taps', () => {
  expect(pageLabel([11])).toBe('12')
  expect(pageLabel([11, 12])).toBe('12–13')
  expect(pageLabel(undefined)).toBe('')
  expect([10, 50, 90].map((x) => tapZone(x, 100))).toEqual(['left', 'middle', 'right'])
})

test('the next in a series is the one numbered after', () => {
  const b = (id: number, series: string | null, seriesIndex: number | null) => ({ id, series, seriesIndex })
  const all = [b(1, 'Lanterns', 1), b(3, 'lanterns', 3), b(2, 'Lanterns', 2), b(9, 'Other', 2), b(5, 'Lanterns', null)]
  expect(nextInSeries(all[0], all)?.id).toBe(2)
  expect(nextInSeries(all[2], all)?.id).toBe(3)
  expect(nextInSeries(all[1], all)).toBeNull()
  expect(nextInSeries(all[4], all)).toBeNull()
  expect(nextInSeries(b(7, null, 1), all)).toBeNull()
})
