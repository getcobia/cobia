// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, test } from 'bun:test'
import { QueryClient, QueryObserver } from '@tanstack/react-query'
mock.module('../../mobile/src/nav', () => ({ useFollow: () => () => true }))
const { onArrival: onMobileArrival, receive: receiveMobile } = await import('../../mobile/src/notifications')
import { type Inbox, type Notice, onArrival as onWebArrival, receive as receiveWeb } from '../src/lib/notifications'

const key = ['notifications']
const retention = 200

function notice(id: number, readAt: number | null = null): Inbox['items'][number] {
  return { id, readAt, kind: 'READY', priority: false, title: 'Ready', body: null, image: null, link: null, createdAt: 1, expiresAt: null, actor: null }
}

for (const [platform, receive, onArrival] of [['web', receiveWeb, onWebArrival], ['Android', receiveMobile, onMobileArrival]] as const) {
  test.each(['read', 'unread', 'unseen unread'] as const)(`${platform} live inbox matches refresh when the evicted row was %s`, async (evicted) => {
    const oldestWasRead = evicted === 'read'
    const visible = evicted === 'unseen unread' ? 60 : retention
    const client = new QueryClient()
    const previous = {
      items: Array.from({ length: visible }, (_, i) => notice(retention - i, i === retention - 1 && oldestWasRead ? 1 : null)),
      unread: oldestWasRead ? retention - 1 : retention,
    }
    const incoming = notice(retention + 1)
    const retained = { items: [incoming, ...previous.items.slice(0, visible - 1)], unread: retention }
    client.setQueryData(key, previous)
    const observer = new QueryObserver(client, { queryKey: key, queryFn: async () => retained, staleTime: Infinity })
    const stop = observer.subscribe(() => {})
    try {
      await receive(client, incoming)
      expect(observer.getCurrentResult().data).toEqual(retained)
      expect((await observer.refetch()).data).toEqual(retained)
    } finally {
      stop()
      client.clear()
    }
  })

  test(`${platform} reconciles an arrival during the first inbox fetch`, async () => {
    const client = new QueryClient()
    const incoming = notice(1)
    const retained = { items: [incoming], unread: 1 }
    const first = Promise.withResolvers<Inbox>()
    const arrivals: number[] = []
    const unsubscribe = onArrival((n) => arrivals.push(n.id))
    let requests = 0
    const observer = new QueryObserver(client, {
      queryKey: key,
      queryFn: async () => (requests++ === 0 ? first.promise : retained),
    })
    const stop = observer.subscribe(() => {})
    try {
      const updated = receive(client, incoming)
      expect(arrivals).toEqual([incoming.id])
      first.resolve({ items: [], unread: 0 })
      await updated
      expect(observer.getCurrentResult().data).toEqual(retained)
    } finally {
      unsubscribe()
      stop()
      client.clear()
    }
  })
}

test.each([
  ['/clips?clip=2#preview', '/clips?clip=2#preview'],
  ['https://cobia.example/clips', null],
  ['//other.example/clips', null],
  ['/\\other.example/clips', null],
  ['/clips/..//other.example', null],
  ['javascript:void(0)', null],
])('marks a desktop notice read and checks its destination (%s)', async (link, destination) => {
  let click: (() => Promise<void>) | undefined
  const globals = {
    document: { hidden: true },
    window: { focus() {}, location: { origin: 'https://cobia.example' } },
    localStorage: { getItem: () => null },
    Notification: class {
      static permission = 'granted'
      set onclick(handler: () => Promise<void>) { click = handler }
    },
    fetch: globalThis.fetch,
  }
  const previous = Object.entries(globals).map(([name]) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const qc = new QueryClient()
  const key = ['notifications']
  const notice: Notice = {
    id: 2, kind: 'INVITE', priority: true, title: 'Invitation', body: null, image: null, link,
    createdAt: 1, expiresAt: null, readAt: null, actor: null,
  }
  qc.setQueryData(key, { items: [], unread: 0 })
  const read = { items: [{ ...notice, readAt: 2 }], unread: 0 }
  const pending = Promise.withResolvers<Response>()
  globalThis.fetch = (() => pending.promise) as typeof fetch
  const visited: string[] = []
  try {
    receiveWeb(qc, notice, async (href) => {
      expect(qc.getQueryData(key)).toEqual(read)
      visited.push(href)
    })
    const clicked = click!()
    expect(visited).toEqual([])
    pending.resolve(Response.json({ data: { markNotificationsRead: read } }))
    await clicked
    expect(qc.getQueryData(key)).toEqual(read)
    expect(visited).toEqual(destination ? [destination] : [])
  } finally {
    qc.clear()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
