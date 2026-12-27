// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import { type BookCard, volume } from '../src/books/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Route: SeriesRoute } = await import('../src/routes/library_.$name.series.$series')

function makeBook(overrides: Partial<BookCard> & { id: number; title: string }): BookCard {
  return {
    library: 'Books',
    authors: ['Author'],
    series: 'Chronicles',
    seriesIndex: null,
    format: 'EPUB',
    length: 100,
    year: null,
    cover: null,
    coverTint: null,
    addedAt: 1,
    reading: null,
    ...overrides,
  }
}

test('volume formats integers, half volumes, and distinct fractional volumes within the same tenth', () => {
  expect(volume(null)).toBeNull()
  expect(volume(undefined)).toBeNull()
  expect(volume(1)).toBe('Book 1')
  expect(volume(10)).toBe('Book 10')
  expect(volume(1.5)).toBe('Book 1.5')
  expect(volume(1.2)).toBe('Book 1.2')
  expect(volume(1.21)).toBe('Book 1.21')
  expect(volume(1.24)).toBe('Book 1.24')
  expect(volume(1.05)).toBe('Book 1.05')
  expect(volume(1.05, 'EPUB')).toBe('Book 1.05')
})

test('a comic is numbered without saying whether it is a volume, an issue or a chapter', () => {
  expect(volume(7, 'CBZ')).toBe('#7')
  expect(volume(12.5, 'CBZ')).toBe('#12.5')
  expect(volume(null, 'CBZ')).toBeNull()
})

test('series page renders distinct labels for fractional volumes in the same tenth', async () => {
  const books = [
    makeBook({ id: 1, title: 'First', seriesIndex: 1 }),
    makeBook({ id: 2, title: 'Interlude A', seriesIndex: 1.21 }),
    makeBook({ id: 3, title: 'Interlude B', seriesIndex: 1.24 }),
    makeBook({ id: 4, title: 'Halfway', seriesIndex: 1.5 }),
  ]

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['books', 'library', 'Books'], books)

  const root = createRootRoute()
  const route = createRoute({ getParentRoute: () => root, path: '/library/$name/series/$series', component: SeriesRoute.options.component })
  const router = createRouter({
    routeTree: root.addChildren([route]),
    history: createMemoryHistory({ initialEntries: ['/library/Books/series/Chronicles'] }),
  })
  await router.load()

  const html = renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )

  expect(html).toContain('>Book 1<')
  expect(html).toContain('>Book 1.21<')
  expect(html).toContain('>Book 1.24<')
  expect(html).toContain('>Book 1.5<')
  expect(html).not.toContain('>Book 1.2<')
})
