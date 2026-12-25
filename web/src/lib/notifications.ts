// SPDX-License-Identifier: AGPL-3.0-or-later
// Someone's notifications: the inbox, live arrivals, and which ones belong in the pill.

import { type NotificationRemoval, removeFromInbox } from '@cobia/shared/notifications'
import { type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { graphql } from '../gql'
import type { InboxFieldsFragment } from '../gql/graphql'
import { type Notice, request } from './api'
import { notifyEnabled } from './notify'

export type { Notice, NotificationKind as NoticeKind } from './api'

export type Inbox = InboxFieldsFragment

graphql(`
  fragment InboxFields on Inbox {
    items {
      ...NotificationFields
    }
    unread
  }
`)

const InboxQuery = graphql(`
  query Inbox {
    notifications(limit: 200) {
      ...InboxFields
    }
  }
`)

const MarkRead = graphql(`
  mutation MarkNotificationsRead($ids: [Int!]) {
    markNotificationsRead(ids: $ids) {
      ...InboxFields
    }
  }
`)

const Delete = graphql(`
  mutation DeleteNotifications($id: Int) {
    deleteNotifications(id: $id) {
      ...InboxFields
    }
  }
`)

const Clear = graphql(`
  mutation ClearNotifications($throughId: Int!) {
    deleteNotifications(throughId: $throughId) {
      ...InboxFields
    }
  }
`)

const KEY = ['notifications']

/** Priority notices older than this have stopped being news. */
const PILL_WINDOW = 24 * 3600

export function useInbox(enabled = true) {
  return useQuery({ queryKey: KEY, queryFn: async () => (await request(InboxQuery)).notifications, enabled, staleTime: 60_000 })
}

/** What belongs in the pill, newest first. */
export function pillNotices(inbox: Inbox | undefined, now = Date.now() / 1000) {
  return (inbox?.items ?? []).filter(
    (n) => n.priority && n.readAt == null && now - n.createdAt < PILL_WINDOW && (n.expiresAt == null || n.expiresAt > now),
  )
}

/** Marks some (or, without ids, all) as read, straight away on screen. */
export function useMarkRead() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (ids?: number[]) => request(MarkRead, { ids }),
    onMutate: (ids) => {
      const now = Math.floor(Date.now() / 1000)
      qc.setQueryData<Inbox>(KEY, (inbox) => {
        if (!inbox) return inbox
        const items = inbox.items.map((n) => (n.readAt == null && (!ids || ids.includes(n.id)) ? { ...n, readAt: now } : n))
        return { items, unread: ids ? Math.max(0, inbox.unread - inbox.items.filter((n) => n.readAt == null && ids.includes(n.id)).length) : 0 }
      })
    },
    onSettled: () => qc.invalidateQueries({ queryKey: KEY }),
  })
}

export function useRemove() {
  const qc = useQueryClient()
  return useMutation({
    mutationFn: (removal: NotificationRemoval) => typeof removal === 'number' ? request(Delete, { id: removal }) : request(Clear, removal),
    onMutate: (removal) => qc.setQueryData<Inbox>(KEY, (inbox) => inbox && removeFromInbox(inbox, removal)),
    onSettled: () => qc.invalidateQueries({ queryKey: KEY }),
  })
}
type Listener = (n: Notice) => void
const listeners = new Set<Listener>()

/** Hears about each notification the moment it arrives. */
export function onArrival(l: Listener) {
  listeners.add(l)
  return () => void listeners.delete(l)
}

/** A notification from the server: refresh the inbox and deliver it to the pill and the OS when the tab is hidden. */
export function receive(qc: QueryClient, n: Notice, navigate?: (href: string) => Promise<void>) {
  const refreshed = refresh(qc)
  listeners.forEach((l) => l(n))
  if (n.priority && document.hidden && notifyEnabled()) {
    const os = new Notification(n.title, { body: n.body ?? undefined, icon: n.image ?? '/favicon.svg', tag: `cobia-${n.id}` })
    os.onclick = async () => {
      window.focus()
      try {
        const { markNotificationsRead } = await request(MarkRead, { ids: [n.id] })
        qc.setQueryData<Inbox>(KEY, markNotificationsRead)
      } catch {
        refresh(qc)
      }
      const link = n.link
      if (!link?.startsWith('/') || link.startsWith('//') || link.includes('\\')) return
      const url = new URL(link, window.location.origin)
      if (url.origin === window.location.origin && !url.pathname.startsWith('//')) {
        await navigate?.(url.pathname + url.search + url.hash)
      }
    }
  }
  return refreshed
}

export function refresh(qc: QueryClient) {
  // An initial fetch can have started before this change and still be in flight.
  const filters = { queryKey: KEY }
  return qc.cancelQueries(filters).then(() => qc.invalidateQueries(filters, { cancelRefetch: false }))
}
