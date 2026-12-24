// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { createMemoryHistory, createRootRoute, createRoute, createRouter, RouterProvider } from '@tanstack/react-router'
import { act, type ReactNode } from 'react'
import Reconciler from 'react-reconciler'
import { DefaultEventPriority } from 'react-reconciler/constants'
import * as feedback from '../src/components/feedback'
import type { Quote } from '../src/books/quotes'

mock.module('../src/music/worklet.ts?worker&url', () => ({ default: 'worklet.js' }))
const { QuoteActions } = await import('../src/books/quotes')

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
  const textOf = (n: Node | string): string => (typeof n === 'string' ? n : n.children.map(textOf).join(''))
  const findAll = (predicate: (n: Node) => boolean): Node[] => {
    const out: Node[] = []
    const walk = (n: Node | string) => {
      if (typeof n === 'string') return
      if (predicate(n)) out.push(n)
      for (const child of n.children) walk(child)
    }
    walk(container)
    return out
  }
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
    text: () => textOf(container),
    findButton(exactLabel: string): Node | undefined {
      return findAll((n) => n.type === 'button' && textOf(n).trim() === exactLabel)[0]
    },
    findCheckboxFor(username: string): Node | undefined {
      const label = findAll((n) => n.type === 'label' && textOf(n).includes(username))[0]
      if (!label) return undefined
      const walk = (n: Node | string): Node | undefined => {
        if (typeof n === 'string') return undefined
        if (n.type === 'input' && n.props.type === 'checkbox') return n
        for (const child of n.children) {
          const hit = walk(child)
          if (hit) return hit
        }
        return undefined
      }
      return walk(label)
    },
  }
}

const sampleQuote: Quote = {
  id: 77,
  name: '',
  mine: true,
  canManage: true,
  public: false,
  link: null,
  linkLive: false,
  createdAt: 1,
  sharedAt: null,
  owner: { id: 1, username: 'owner', avatar: null },
  source: { label: 'Chapter 1' },
  quote: { text: 'Fear is the mind-killer.', range: { start: 0, end: 24 } },
  recipients: [],
}

const people = [
  { id: 10, username: 'alice', avatar: null },
  { id: 20, username: 'bob', avatar: null },
]

const realFetch = globalThis.fetch
const prevActEnv = (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT
const prevDocument = globalThis.document
const prevWindow = globalThis.window
const prevLocation = globalThis.location
const prevScrollTo = globalThis.scrollTo
const prevResizeObserver = globalThis.ResizeObserver

afterEach(() => {
  mock.restore()
  globalThis.fetch = realFetch
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = prevActEnv
  if (prevDocument === undefined) Reflect.deleteProperty(globalThis, 'document')
  else globalThis.document = prevDocument
  if (prevWindow === undefined) Reflect.deleteProperty(globalThis, 'window')
  else globalThis.window = prevWindow
  if (prevLocation === undefined) Reflect.deleteProperty(globalThis, 'location')
  else globalThis.location = prevLocation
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

function setupEnv() {
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true
  globalThis.document = {
    title: '',
    documentElement: { dataset: {} },
    addEventListener: () => {},
    removeEventListener: () => {},
  } as unknown as Document
  globalThis.window = { origin: 'http://localhost', location: { origin: 'http://localhost' } } as unknown as Window & typeof globalThis
  globalThis.location = { origin: 'http://localhost' } as Location
  globalThis.scrollTo = (() => {}) as typeof scrollTo
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver
}

async function mountQuoteActions(qc: QueryClient) {
  const root = createRootRoute()
  const idx = createRoute({
    getParentRoute: () => root,
    path: '/',
    component: () => <QuoteActions quote={sampleQuote} onClose={() => {}} />,
  })
  const router = createRouter({ routeTree: root.addChildren([idx]), history: createMemoryHistory({ initialEntries: ['/'] }) })
  await router.load()
  const ui = createRenderer()
  ui.render(
    <QueryClientProvider client={qc}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  await flush()
  return ui
}

test('a delayed quote share preserves a newer recipient selection made while sending', async () => {
  setupEnv()
  spyOn(feedback, 'toast').mockReturnValue(0)
  spyOn(feedback, 'toastError').mockReturnValue(undefined)

  const sentUsers: number[][] = []
  const resolvers: Array<() => void> = []

  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    const body = JSON.parse(String(init?.body ?? '{}')) as { query?: string; variables?: { users?: number[] } }
    if (body.query?.includes('shareClip')) {
      sentUsers.push(body.variables?.users ?? [])
      await new Promise<void>((resolve) => {
        resolvers.push(resolve)
      })
      return new Response(JSON.stringify({ data: { shareClip: { id: 77 } } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    return new Response(JSON.stringify({ data: { users: people, server: { publicUrl: null, clips: true }, viewer: { id: 1, username: 'owner', permissions: {} }, clipAllowance: { canLink: false } } }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['people'], people)
  qc.setQueryData(['clips', 'allowance'], { canLink: false })

  const ui = await mountQuoteActions(qc)

  // Open picker and select alice
  act(() => {
    ;(ui.findButton('Send to')?.props.onClick as (() => void) | undefined)?.()
  })
  act(() => {
    ;(ui.findCheckboxFor('alice')?.props.onChange as ((e: { target: { checked: boolean } }) => void) | undefined)?.({
      target: { checked: true },
    })
  })
  expect(ui.findCheckboxFor('alice')?.props.checked).toBe(true)

  // Press Send (first request stays pending)
  act(() => {
    ;(ui.findButton('Send')?.props.onClick as (() => void) | undefined)?.()
  })
  expect(sentUsers).toEqual([[10]])

  // Change selection to bob while first request is still pending
  act(() => {
    ;(ui.findCheckboxFor('alice')?.props.onChange as ((e: { target: { checked: boolean } }) => void) | undefined)?.({
      target: { checked: false },
    })
  })
  act(() => {
    ;(ui.findCheckboxFor('bob')?.props.onChange as ((e: { target: { checked: boolean } }) => void) | undefined)?.({
      target: { checked: true },
    })
  })
  expect(ui.findCheckboxFor('alice')?.props.checked).toBe(false)
  expect(ui.findCheckboxFor('bob')?.props.checked).toBe(true)

  // Resolve first request
  await act(async () => {
    resolvers.shift()?.()
  })
  await flush()

  // Bob's selection must survive
  expect(ui.findCheckboxFor('bob')?.props.checked).toBe(true)
  expect(ui.findButton('Send')).toBeDefined()

  // Now send to bob and resolve -> selection clears cleanly
  act(() => {
    ;(ui.findButton('Send')?.props.onClick as (() => void) | undefined)?.()
  })
  expect(sentUsers).toEqual([[10], [20]])
  await act(async () => {
    resolvers.shift()?.()
  })
  await flush()
  expect(ui.findCheckboxFor('bob')?.props.checked).toBe(false)
  expect(ui.findButton('Send')).toBeUndefined()

  ui.unmount()
  qc.clear()
})

test('a failed quote share keeps the selection and remains retryable', async () => {
  setupEnv()
  spyOn(feedback, 'toast').mockReturnValue(0)
  const errSpy = spyOn(feedback, 'toastError').mockReturnValue(undefined)

  let attempt = 0
  const sentUsers: number[][] = []
  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    const body = JSON.parse(String(init?.body ?? '{}')) as { query?: string; variables?: { users?: number[] } }
    if (body.query?.includes('shareClip')) {
      attempt += 1
      sentUsers.push(body.variables?.users ?? [])
      if (attempt === 1) throw new Error('Network down')
      return new Response(JSON.stringify({ data: { shareClip: { id: 77 } } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    }
    return new Response(JSON.stringify({ data: { users: people, server: { publicUrl: null, clips: true }, viewer: { id: 1, username: 'owner', permissions: {} }, clipAllowance: { canLink: false } } }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    })
  }) as unknown as typeof fetch

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false, retryOnMount: false } } })
  qc.setQueryData(['people'], people)
  qc.setQueryData(['clips', 'allowance'], { canLink: false })

  const ui = await mountQuoteActions(qc)

  act(() => {
    ;(ui.findButton('Send to')?.props.onClick as (() => void) | undefined)?.()
  })
  act(() => {
    ;(ui.findCheckboxFor('alice')?.props.onChange as ((e: { target: { checked: boolean } }) => void) | undefined)?.({
      target: { checked: true },
    })
  })

  // First attempt fails
  act(() => {
    ;(ui.findButton('Send')?.props.onClick as (() => void) | undefined)?.()
  })
  await flush()
  expect(errSpy).toHaveBeenCalledTimes(1)
  expect(ui.findCheckboxFor('alice')?.props.checked).toBe(true)
  expect(ui.findButton('Send')?.props.disabled).toBeFalsy()

  // Retry succeeds and clears selection
  act(() => {
    ;(ui.findButton('Send')?.props.onClick as (() => void) | undefined)?.()
  })
  await flush()
  expect(sentUsers).toEqual([[10], [10]])
  expect(ui.findCheckboxFor('alice')?.props.checked).toBe(false)
  expect(ui.findButton('Send')).toBeUndefined()

  ui.unmount()
  qc.clear()
})
