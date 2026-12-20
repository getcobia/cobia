// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import type { Quote } from '../src/books/quotes'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { Route: BookRoute } = await import('../src/routes/book.$id')
const { useQuotes } = await import('../src/books/quotes')

const sampleBook = {
  id: 9,
  library: 'Books',
  title: 'The Left Hand of Darkness',
  authors: ['Ursula K. Le Guin'],
  series: null,
  seriesIndex: null,
  year: 1969,
  cover: null,
  length: 1000,
  addedAt: 1,
  reading: null,
  description: null,
  publisher: null,
  published: null,
  language: 'en',
  isbn: null,
  genres: [],
  format: 'EPUB',
  chapterCount: 20,
  pages: 304,
  rating: null,
  size: 400000,
  provider: null,
  providerUrl: null,
  fetched: true,
  coverTint: null,
  content: '/api/books/9/content',
  files: '/api/books/9/files',
  file: '/api/books/9/file',
}

function makeQuote(id: number, mine: boolean, range: { start: number; end: number } | null): Quote {
  return {
    id,
    name: `Quote ${id}`,
    mine,
    canManage: mine,
    public: false,
    link: null,
    linkLive: false,
    createdAt: 1,
    sharedAt: mine ? null : 2,
    owner: { id: mine ? 1 : 2, username: mine ? 'alice' : 'bob', avatar: null },
    source: { label: 'Chapter 1' },
    quote: { text: `Stored text ${id}`, range },
    recipients: [],
  }
}

async function renderBookWithQuotes(clips: Quote[]) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['auth'], { server: { clips: true }, viewer: { id: 1, username: 'alice', permissions: { editMetadata: false } } })
  qc.setQueryData(['books', 'book', 9], sampleBook)
  qc.setQueryData(['books', 'library', 'Books'], [])
  qc.setQueryData(['clips', 'book', 9], { clips })

  const root = createRootRoute()
  const bookRoute = createRoute({ getParentRoute: () => root, path: '/book/$id', component: BookRoute.options.component })
  const router = createRouter({ routeTree: root.addChildren([bookRoute]), history: createMemoryHistory({ initialEntries: ['/book/9'] }) })
  await router.load()

  let marksCount = -1
  function Probe() {
    marksCount = useQuotes(9).length
    return null
  }

  const html = renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <Probe />
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  qc.clear()
  return { html, marksCount }
}

test('book details keeps the Clips shortcut when all owned quotes have null ranges while reader omits unplaceable marks', async () => {
  const { html, marksCount } = await renderBookWithQuotes([makeQuote(1, true, null)])
  expect(html).toContain('1 quote')
  expect(html).toContain('/clips')
  expect(marksCount).toBe(0)
})

test('book details counts both matched and unmatched owned quotes while reader keeps only highlightable marks', async () => {
  const { html, marksCount } = await renderBookWithQuotes([
    makeQuote(1, true, { start: 10, end: 40 }),
    makeQuote(2, true, null),
    makeQuote(3, false, { start: 50, end: 80 }),
    makeQuote(4, false, null),
  ])
  expect(html).toContain('2 quotes')
  expect(marksCount).toBe(2)
})
