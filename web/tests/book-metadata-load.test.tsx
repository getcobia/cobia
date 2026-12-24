// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { act, type ReactNode } from 'react'
import Reconciler from 'react-reconciler'
import { DefaultEventPriority } from 'react-reconciler/constants'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
mock.module('../src/books/Reader', () => ({
  Reader: ({ book }: { book: { title: string } }) => <div data-testid="reader">{book.title}</div>,
}))

const { Route: BookRoute } = await import('../src/routes/book.$id')
const { Route: ReadRoute } = await import('../src/routes/read.$id')

type Node = { type: string; props: Record<string, unknown>; children: Array<Node | string> }

function createRenderer() {
  const container: Node = { type: 'root', props: {}, children: [] }
  const append = (parent: Node, child: Node | string) => {
    parent.children.push(child)
  }
  const remove = (parent: Node, child: Node | string) => {
    const idx = parent.children.indexOf(child)
    if (idx >= 0) parent.children.splice(idx, 1)
  }
  const insertBefore = (parent: Node, child: Node | string, before: Node | string) => {
    remove(parent, child)
    const idx = parent.children.indexOf(before)
    if (idx >= 0) parent.children.splice(idx, 0, child)
    else parent.children.push(child)
  }
  const reconciler = Reconciler({
    supportsMutation: true,
    supportsPersistence: false,
    supportsHydration: false,
    isPrimaryRenderer: true,
    noTimeout: -1,
    createInstance: (type: string, props: Record<string, unknown>) => ({ type, props, children: [] }),
    createTextInstance: (text: string) => text,
    appendInitialChild: append,
    appendChild: append,
    appendChildToContainer: append,
    removeChild: remove,
    removeChildFromContainer: remove,
    insertBefore,
    insertInContainerBefore: insertBefore,
    commitUpdate: (instance: Node, _type: string, _prev: Record<string, unknown>, next: Record<string, unknown>) => {
      instance.props = next
    },
    commitTextUpdate: () => {},
    finalizeInitialChildren: () => false,
    shouldSetTextContent: () => false,
    getRootHostContext: () => ({}),
    getChildHostContext: (ctx: unknown) => ctx,
    getPublicInstance: (instance: Node) => instance,
    prepareForCommit: () => null,
    resetAfterCommit: () => {},
    preparePortalMount: () => {},
    clearContainer: (root: Node) => {
      root.children = []
    },
    scheduleTimeout: setTimeout,
    cancelTimeout: clearTimeout,
    getCurrentUpdatePriority: () => DefaultEventPriority,
    resolveUpdatePriority: () => DefaultEventPriority,
    setCurrentUpdatePriority: () => {},
    maySuspendCommit: () => false,
    preloadInstance: () => true,
    startSuspendingCommit: () => {},
    suspendInstance: () => {},
    waitForCommitToBeReady: () => null,
    NotPendingTransition: null,
    HostTransitionContext: { $$typeof: Symbol.for('react.context'), _currentValue: null } as never,
    resetFormInstance: () => {},
    requestPostPaintCallback: () => {},
    shouldAttemptEagerTransition: () => false,
    trackSchedulerEvent: () => {},
    resolveEventType: () => null,
    resolveEventTimeStamp: () => -1.1,
    detachDeletedInstance: () => {},
  } as never)

  const root = reconciler.createContainer(container, 0, null, false, null, '', () => {}, () => {}, () => {}, () => {})
  return {
    render(el: ReactNode) {
      act(() => {
        reconciler.updateContainer(el, root, null, () => {})
      })
    },
    unmount() {
      act(() => {
        reconciler.updateContainer(null, root, null, () => {})
      })
    },
    text(): string {
      const walk = (n: Node | string): string => (typeof n === 'string' ? n : n.children.map(walk).join(''))
      return walk(container)
    },
    findButton(label: string): Node | undefined {
      const walk = (n: Node | string): Node | undefined => {
        if (typeof n === 'string') return undefined
        if (n.type === 'button' && n.children.map((c) => (typeof c === 'string' ? c : '')).join('').includes(label)) return n
        for (const child of n.children) {
          const hit = walk(child)
          if (hit) return hit
        }
        return undefined
      }
      return walk(container)
    },
  }
}

const sampleBook = {
  id: 42,
  library: 'Books',
  title: 'Dune',
  authors: ['Frank Herbert'],
  series: null,
  seriesIndex: null,
  year: 1965,
  cover: null,
  length: 1000,
  addedAt: 1,
  reading: null,
  description: 'Desert planet',
  publisher: null,
  published: null,
  language: 'en',
  isbn: null,
  genres: [],
  format: 'EPUB',
  chapterCount: 10,
  pages: 412,
  rating: null,
  size: 512000,
  provider: null,
  providerUrl: null,
  fetched: true,
  coverTint: null,
  content: '/api/books/42/content',
  files: '/api/books/42/files',
  file: '/api/books/42/file',
}

const realFetch = globalThis.fetch
const prevActEnv = (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT
const prevDocument = globalThis.document
const prevWindow = globalThis.window
const prevScrollTo = globalThis.scrollTo
const prevResizeObserver = globalThis.ResizeObserver

afterEach(() => {
  globalThis.fetch = realFetch
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = prevActEnv
  if (prevDocument === undefined) Reflect.deleteProperty(globalThis, 'document')
  else globalThis.document = prevDocument
  if (prevWindow === undefined) Reflect.deleteProperty(globalThis, 'window')
  else globalThis.window = prevWindow
  if (prevScrollTo === undefined) Reflect.deleteProperty(globalThis, 'scrollTo')
  else globalThis.scrollTo = prevScrollTo
  if (prevResizeObserver === undefined) Reflect.deleteProperty(globalThis, 'ResizeObserver')
  else globalThis.ResizeObserver = prevResizeObserver
})

async function flush() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 10))
  })
}

test('book details page shows retry on metadata failure, recovers on retry, and reserves missing copy for null', async () => {
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true
  globalThis.document = { title: '', documentElement: { dataset: {} } } as unknown as Document
  globalThis.window = { origin: 'http://localhost' } as Window & typeof globalThis
  globalThis.scrollTo = (() => {}) as typeof scrollTo
  globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver

  let mode: 'fail' | 'book' | 'null' = 'fail'
  const requestedUrls: string[] = []
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
    requestedUrls.push(url)
    if (url === '/api/graphql') {
      const body = JSON.parse(String(init?.body ?? '{}')) as { query?: string }
      if (body.query?.includes('book(id:')) {
        if (mode === 'fail') throw new Error('Offline')
        return new Response(JSON.stringify({ data: { book: mode === 'book' ? sampleBook : null } }), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        })
      }
      if (body.query?.includes('books(library:')) {
        return new Response(JSON.stringify({ data: { books: [] } }), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        })
      }
    }
    return new Response(JSON.stringify({ data: { server: { clips: false }, viewer: null } }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['auth'], { server: { clips: false }, viewer: null })
  const root = createRootRoute()
  const bookRoute = createRoute({ getParentRoute: () => root, path: '/book/$id', component: BookRoute.options.component })
  const router = createRouter({ routeTree: root.addChildren([bookRoute]), history: createMemoryHistory({ initialEntries: ['/book/42'] }) })
  await router.load()

  const ui = createRenderer()
  ui.render(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  await flush()

  expect(ui.text()).toContain("Couldn't load this book")
  expect(ui.text()).not.toContain("isn't here anymore")
  expect(requestedUrls.some((u) => u.includes('/content'))).toBe(false)

  const retryBtn = ui.findButton('Try again')
  expect(retryBtn).toBeDefined()
  mode = 'book'
  act(() => {
    ;(retryBtn?.props.onClick as (() => void) | undefined)?.()
  })
  await flush()

  expect(ui.text()).toContain('Dune')
  expect(ui.text()).not.toContain('Try again')

  mode = 'null'
  await act(async () => {
    await qc.refetchQueries({ queryKey: ['books', 'book', 42] })
  })
  await flush()
  expect(ui.text()).toContain("This book isn't here anymore")
  expect(ui.text()).not.toContain('Try again')

  ui.unmount()
  qc.clear()
})

test('reader route shows retry on metadata failure before loading content, recovers on retry, and reserves missing copy for null', async () => {
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true
  globalThis.document = { title: '', documentElement: { dataset: {} } } as unknown as Document
  globalThis.window = { origin: 'http://localhost' } as Window & typeof globalThis
  globalThis.scrollTo = (() => {}) as typeof scrollTo
  globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver

  let mode: 'fail' | 'book' | 'null' = 'fail'
  const requestedUrls: string[] = []
  globalThis.fetch = (async (input: RequestInfo | URL) => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
    requestedUrls.push(url)
    if (url === '/api/graphql') {
      if (mode === 'fail') throw new Error('Offline')
      return new Response(JSON.stringify({ data: { book: mode === 'book' ? sampleBook : null } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    return new Response(JSON.stringify({ blocks: [], chapters: [], length: 1000 }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const root = createRootRoute()
  const readRoute = createRoute({
    getParentRoute: () => root,
    path: '/read/$id',
    validateSearch: ReadRoute.options.validateSearch,
    component: ReadRoute.options.component,
  })
  const router = createRouter({ routeTree: root.addChildren([readRoute]), history: createMemoryHistory({ initialEntries: ['/read/42'] }) })
  await router.load()

  const ui = createRenderer()
  ui.render(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  await flush()

  expect(ui.text()).toContain("Couldn't load this book")
  expect(ui.text()).not.toContain("isn't here anymore")
  expect(requestedUrls.some((u) => u.includes('/content'))).toBe(false)

  const retryBtn = ui.findButton('Try again')
  expect(retryBtn).toBeDefined()
  mode = 'book'
  act(() => {
    ;(retryBtn?.props.onClick as (() => void) | undefined)?.()
  })
  await flush()

  expect(ui.text()).toContain('Dune')
  expect(requestedUrls.some((u) => u.includes('/content'))).toBe(true)

  mode = 'null'
  await act(async () => {
    await qc.refetchQueries({ queryKey: ['books', 'book', 42] })
  })
  await flush()
  expect(ui.text()).toContain("This book isn't here anymore")
  expect(ui.text()).not.toContain('Try again')

  ui.unmount()
  qc.clear()
})
