// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import { shelve } from '@cobia/shared/books'
import type { BookCard, BookDetail } from '../src/books/api'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Route: BookRoute } = await import('../src/routes/book.$id')
const { Route: SeriesRoute } = await import('../src/routes/library_.$name.series.$series')

function makeBook(overrides: Partial<BookCard> & { id: number; title: string }): BookCard {
  return {
    library: 'Books',
    authors: [],
    series: null,
    seriesIndex: null,
    year: null,
    cover: null,
    coverTint: null,
    addedAt: 1,
    reading: null,
    ...overrides,
  }
}

function makeDetail(card: BookCard): BookDetail {
  return {
    ...card,
    description: null,
    publisher: null,
    published: null,
    language: null,
    isbn: null,
    pages: null,
    rating: null,
    genres: [],
    length: 1000,
    chapterCount: 5,
    format: 'EPUB',
    size: 100_000,
    content: `/books/${card.id}/content`,
    file: `/books/${card.id}/file`,
    provider: null,
    providerUrl: null,
  }
}

async function renderRoute(path: string, initialEntry: string, component: any, qc: QueryClient) {
  const root = createRootRoute()
  const route = createRoute({ getParentRoute: () => root, path, component })
  const router = createRouter({
    routeTree: root.addChildren([route]),
    history: createMemoryHistory({ initialEntries: [initialEntry] }),
  })
  await router.load()
  return renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
}

test('book details match other volumes in the same series case-insensitively like shelves and series pages', async () => {
  const first = makeBook({ id: 1, title: 'Volume One', authors: ['Author A'], series: 'Saga', seriesIndex: 1 })
  const second = makeBook({ id: 2, title: 'Volume Two', authors: ['Author B'], series: 'SAGA', seriesIndex: 2 })
  const library = [first, second]

  const shelves = shelve(library)
  expect(shelves).toHaveLength(1)
  expect(shelves[0].kind).toBe('series')

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['books', 'library', 'Books'], library)
  qc.setQueryData(['books', 'book', 1], makeDetail(first))
  qc.setQueryData(['clips', 'book', 1], [])

  const seriesHtml = await renderRoute('/library/$name/series/$series', '/library/Books/series/Saga', SeriesRoute.options.component, qc)
  expect(seriesHtml).toContain('Book 1')
  expect(seriesHtml).toContain('Book 2')

  const detailHtml = await renderRoute('/book/$id', '/book/1', BookRoute.options.component, qc)
  expect(detailHtml).toContain('More in Saga')
  expect(detailHtml).toContain('Volume Two')
})

test('book details fall back to other books by the same author when no other series volume exists', async () => {
  const solo = makeBook({ id: 10, title: 'Lone Volume', authors: ['Ursula'], series: 'Earthsea', seriesIndex: 1 })
  const sameAuthor = makeBook({ id: 11, title: 'Other Story', authors: ['Ursula'], series: null })
  const unrelated = makeBook({ id: 12, title: 'Elsewhere', authors: ['Someone Else'], series: 'Different' })

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['books', 'library', 'Books'], [solo, sameAuthor, unrelated])
  qc.setQueryData(['books', 'book', 10], makeDetail(solo))
  qc.setQueryData(['clips', 'book', 10], [])

  const detailHtml = await renderRoute('/book/$id', '/book/10', BookRoute.options.component, qc)
  expect(detailHtml).toContain('More by Ursula')
  expect(detailHtml).toContain('Other Story')
  expect(detailHtml).not.toContain('Elsewhere')
})
