// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { renderToStaticMarkup } from 'react-dom/server'
import { type BookCard, bookQuery } from '../src/books/api'
import * as ui from '../src/components/ui'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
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

async function captureReadProps(qc: QueryClient) {
  const original = ui.ButtonLink
  let captured: Record<string, any> | undefined
  spyOn(ui, 'ButtonLink').mockImplementation(((props: any) => {
    if (props.to === '/read/$id') captured = props
    return original(props)
  }) as typeof ui.ButtonLink)

  const root = createRootRoute()
  const route = createRoute({ getParentRoute: () => root, path: '/library/$name/series/$series', component: SeriesRoute.options.component })
  const router = createRouter({
    routeTree: root.addChildren([route]),
    history: createMemoryHistory({ initialEntries: ['/library/Books/series/Saga'] }),
  })
  await router.load()
  renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return captured
}

test('hovering or focusing Read swallows speculative book lookup failures and lets navigation retry', async () => {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['books', 'library', 'Books'], [
    makeBook({ id: 7, title: 'Volume One', seriesIndex: 1 }),
    makeBook({ id: 8, title: 'Volume Two', seriesIndex: 2 }),
  ])

  const readProps = await captureReadProps(qc)
  expect(readProps).toBeDefined()
  expect(typeof readProps!.onPointerEnter).toBe('function')
  expect(typeof readProps!.onFocus).toBe('function')

  const requestedUrls: string[] = []
  let failBook = true
  globalThis.fetch = (async (input: RequestInfo | URL) => {
    const url = String(input)
    requestedUrls.push(url)
    if (url.includes('/graphql')) {
      if (failBook) throw new Error('Offline')
      return new Response(
        JSON.stringify({
          data: {
            book: {
              ...makeBook({ id: 7, title: 'Volume One', seriesIndex: 1 }),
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
              content: '/books/7/content',
              file: '/books/7/file',
              provider: null,
              providerUrl: null,
            },
          },
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      )
    }
    return new Response(JSON.stringify({ chapters: [], blocks: [] }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  const unhandled: unknown[] = []
  const onUnhandled = (reason: unknown) => {
    unhandled.push(reason)
  }
  process.on('unhandledRejection', onUnhandled)
  try {
    // Trigger hover and focus without awaiting, matching DOM event dispatch.
    readProps!.onPointerEnter()
    await Bun.sleep(10)
    readProps!.onFocus()
    await Bun.sleep(10)
  } finally {
    process.off('unhandledRejection', onUnhandled)
  }

  expect(unhandled).toEqual([])
  expect(requestedUrls.some((u) => u.includes('/books/7/content'))).toBe(false)

  // Actual navigation can still retry and succeed once the server recovers.
  failBook = false
  const loaded = await qc.fetchQuery(bookQuery(7))
  expect(loaded?.id).toBe(7)
  expect(loaded?.content).toBe('/books/7/content')

  // Subsequent hover/focus prefetches the book content once details are reachable.
  await readProps!.onFocus()
  expect(requestedUrls.some((u) => u.includes('/books/7/content'))).toBe(true)
})
