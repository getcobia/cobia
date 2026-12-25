// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import type { BookCard } from '../src/books/api'
import * as ui from '../src/components/ui'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { BookLibrary } = await import('../src/books/Library')
const { Route: SeriesRoute } = await import('../src/routes/library_.$name.series.$series')

const realFetch = globalThis.fetch

afterEach(() => {
  globalThis.fetch = realFetch
  mock.restore()
})

function makeBook(overrides: Partial<BookCard> & { id: number; title: string }): BookCard {
  return {
    library: 'Books',
    authors: ['Author'],
    series: 'Saga',
    seriesIndex: 1,
    year: null,
    cover: null,
    coverTint: null,
    addedAt: 1,
    reading: null,
    ...overrides,
  }
}

async function renderSeries(qc: QueryClient) {
  const root = createRootRoute()
  const route = createRoute({ getParentRoute: () => root, path: '/library/$name/series/$series', component: SeriesRoute.options.component })
  const router = createRouter({
    routeTree: root.addChildren([route]),
    history: createMemoryHistory({ initialEntries: ['/library/Books/series/Saga'] }),
  })
  await router.load()
  return renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
}

function renderLibrary(qc: QueryClient) {
  const root = createRootRoute()
  const route = createRoute({
    getParentRoute: () => root,
    path: '/library/$name',
    component: () => <BookLibrary name="Books" />,
  })
  const router = createRouter({
    routeTree: root.addChildren([route]),
    history: createMemoryHistory({ initialEntries: ['/library/Books'] }),
  })
  return router.load().then(() =>
    renderToStaticMarkup(
      <QueryClientProvider client={qc}>
        <RouterProvider router={router} />
      </QueryClientProvider>,
    ),
  )
}

test('book library and series pages show retryable errors on failed initial load, retain cached books on background failure, and distinguish empty results', async () => {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  const queryKey = ['books', 'library', 'Books']

  // 0. Pending initial load with empty cache renders loading skeletons.
  expect(await renderLibrary(qc)).toContain('bone ')
  expect(await renderSeries(qc)).toContain('bone ')

  // 1. Failed initial load with empty cache shows retryable error instead of skeleton or empty state.
  await expect(
    qc.fetchQuery({
      queryKey,
      queryFn: async () => {
        throw new Error('Offline')
      },
    }),
  ).rejects.toThrow('Offline')

  const originalButton = ui.Button
  const retryHandlers: Array<() => void> = []
  spyOn(ui, 'Button').mockImplementation(((props: any) => {
    if (props.children === 'Try again' && typeof props.onClick === 'function') retryHandlers.push(props.onClick)
    return originalButton(props)
  }) as typeof ui.Button)

  const failedLibraryHtml = await renderLibrary(qc)
  expect(failedLibraryHtml).toContain("Couldn&#x27;t load this library")
  expect(failedLibraryHtml).toContain('Try again')
  expect(failedLibraryHtml).not.toContain('This library is empty')
  expect(failedLibraryHtml).not.toContain('bone ')

  const failedSeriesHtml = await renderSeries(qc)
  expect(failedSeriesHtml).toContain("Couldn&#x27;t load this series")
  expect(failedSeriesHtml).toContain('Try again')
  expect(failedSeriesHtml).not.toContain('here anymore')
  expect(failedSeriesHtml).not.toContain('bone ')
  expect(retryHandlers).toHaveLength(2)

  // 2. Successful fetch recovers both views.
  const books = [
    makeBook({ id: 1, title: 'Volume One', seriesIndex: 1 }),
    makeBook({ id: 2, title: 'Volume Two', seriesIndex: 2 }),
  ]
  await qc.fetchQuery({ queryKey, queryFn: async () => books })

  const loadedLibraryHtml = await renderLibrary(qc)
  expect(loadedLibraryHtml).toContain('Saga')
  expect(loadedLibraryHtml).not.toContain('Try again')

  const loadedSeriesHtml = await renderSeries(qc)
  expect(loadedSeriesHtml).toContain('Book 1')
  expect(loadedSeriesHtml).toContain('Book 2')
  expect(loadedSeriesHtml).not.toContain('Try again')

  // 3. Background refetch failure retains cached books.
  await expect(
    qc.fetchQuery({
      queryKey,
      queryFn: async () => {
        throw new Error('Temporary outage')
      },
    }),
  ).rejects.toThrow('Temporary outage')

  const staleLibraryHtml = await renderLibrary(qc)
  expect(staleLibraryHtml).toContain('Saga')
  expect(staleLibraryHtml).not.toContain('Try again')

  const staleSeriesHtml = await renderSeries(qc)
  expect(staleSeriesHtml).toContain('Book 1')
  expect(staleSeriesHtml).not.toContain('Try again')

  // 4. Successful empty result renders empty copy, not error copy.
  await qc.fetchQuery({ queryKey, queryFn: async () => [] })

  const emptyLibraryHtml = await renderLibrary(qc)
  expect(emptyLibraryHtml).toContain('This library is empty')
  expect(emptyLibraryHtml).not.toContain('Try again')

  const emptySeriesHtml = await renderSeries(qc)
  expect(emptySeriesHtml).toContain('here anymore')
  expect(emptySeriesHtml).not.toContain('Try again')
})
