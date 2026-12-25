// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider, QueryObserver } from '@tanstack/react-query'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import * as feedback from '../src/components/feedback'
import { type Inbox, useMarkRead } from '../src/lib/notifications'

const key = ['notifications']
const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

function notice(id: number, readAt: number | null = null): Inbox['items'][number] {
  return { id, readAt, kind: 'READY', priority: false, title: 'Ready', body: null, image: null, link: null, createdAt: 1, expiresAt: null, actor: null }
}

/** Renders the hook once and hands back its mutate, the way a component would hold it. */
function markRead(client: QueryClient) {
  let mutate!: (ids?: number[]) => void
  function Probe() {
    mutate = useMarkRead().mutate
    return null
  }
  renderToStaticMarkup(createElement(QueryClientProvider, { client }, createElement(Probe)))
  return mutate
}

test('a failed mark all read puts back the unread state and surfaces the error when the refresh fails too', async () => {
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(async () => Response.json({ errors: [{ message: 'Mutation failed' }] }))
  const toast = spyOn(feedback, 'toastError').mockImplementation(() => {})
  const client = new QueryClient()
  client.setQueryData<Inbox>(key, { items: [notice(1)], unread: 1 })
  const observer = new QueryObserver(client, {
    queryKey: key,
    queryFn: async () => {
      throw new Error('Refresh failed')
    },
    retry: false,
    staleTime: 0,
  })
  const stop = observer.subscribe(() => {})
  try {
    markRead(client)(undefined)
    await tick()
    await tick()
    expect(client.getQueryData<Inbox>(key)).toEqual({ items: [notice(1)], unread: 1 })
    expect(toast).toHaveBeenCalledTimes(1)
  } finally {
    stop()
    toast.mockRestore()
    fetch.mockRestore()
    client.clear()
  }
})

test('a failed mark read leaves alone what a later successful update changed in the same second', async () => {
  let fail!: () => void
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(
    () => new Promise((resolve) => (fail = () => resolve(Response.json({ errors: [{ message: 'Mutation failed' }] })))),
  )
  const toast = spyOn(feedback, 'toastError').mockImplementation(() => {})
  const client = new QueryClient()
  client.setQueryData<Inbox>(key, { items: [notice(1), notice(2)], unread: 2 })
  try {
    markRead(client)(undefined)
    await tick()
    await tick()
    const sameSecond = Math.floor(client.getQueryData<Inbox>(key)!.items[0].readAt!)
    client.setQueryData<Inbox>(key, (inbox) => inbox && { ...inbox, items: inbox.items.map((n) => (n.id === 1 ? { ...n, readAt: sameSecond } : n)) })
    fail()
    await tick()
    await tick()
    expect(client.getQueryData<Inbox>(key)).toEqual({ items: [notice(1, sameSecond), notice(2)], unread: 1 })
  } finally {
    toast.mockRestore()
    fetch.mockRestore()
    client.clear()
  }
})

test('a failed mark all read restores unseen unread counts without inflating a newer server inbox', async () => {
  let fail!: () => void
  const fetch = spyOn(globalThis, 'fetch').mockImplementation(
    () => new Promise((resolve) => (fail = () => resolve(Response.json({ errors: [{ message: 'Mutation failed' }] })))),
  )
  const toast = spyOn(feedback, 'toastError').mockImplementation(() => {})
  const client = new QueryClient()
  try {
    client.setQueryData<Inbox>(key, { items: [notice(1)], unread: 5 })
    markRead(client)(undefined)
    await tick()
    fail()
    await tick()
    await tick()
    expect(client.getQueryData<Inbox>(key)).toEqual({ items: [notice(1)], unread: 5 })

    client.setQueryData<Inbox>(key, { items: [notice(1, 10)], unread: 4 })
    markRead(client)(undefined)
    await tick()
    fail()
    await tick()
    await tick()
    expect(client.getQueryData<Inbox>(key)).toEqual({ items: [notice(1, 10)], unread: 4 })

    client.setQueryData<Inbox>(key, { items: [notice(1)], unread: 5 })
    markRead(client)(undefined)
    await tick()
    client.setQueryData<Inbox>(key, { items: [notice(1, 10)], unread: 3 })
    fail()
    await tick()
    await tick()
    expect(client.getQueryData<Inbox>(key)).toEqual({ items: [notice(1, 10)], unread: 3 })
  } finally {
    toast.mockRestore()
    fetch.mockRestore()
    client.clear()
  }
})
