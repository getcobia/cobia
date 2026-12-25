// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, mock, spyOn, test } from 'bun:test'
import './mockReactNative'
import { SignOutDocument } from './gql/graphql'

const secure = new Map<string, string>()
const restored = { id: 'restored', url: 'https://restored.test', userId: 2, username: 'reader' }
let finishDelete!: () => void
const delay = new Promise<void>((resolve) => {
  finishDelete = resolve
})
mock.module('expo-secure-store', () => ({
  getItem: (key: string) => {
    if (key === 'token.restored') throw new Error('Invalidated key')
    return secure.get(key)
  },
  setItem: (key: string, value: string) => secure.set(key, value),
  deleteItemAsync: async (key: string) => {
    if (key === 'token.restored') await delay
    else await Promise.resolve()
    secure.delete(key)
  },
}))
mock.module('react-native', () => ({ Linking: {}, AppState: { currentState: 'background' }, PermissionsAndroid: {}, TurboModuleRegistry: { get: () => null } }))
let last: Record<string, number> = {}
mock.module('./storage', () => ({
  read: (key: string) => (key === 'servers' ? [restored] : null),
  write: () => {},
  stored: (key: string) => key === 'notify.last'
    ? { get: () => last, set: (value: typeof last) => { last = value } }
    : { get: () => true },
}))
const { apiOf, forget, save, servers, tokenOf } = await import('./servers')

test('a late authentication failure only invalidates the client that made the request', async () => {
  const url = 'https://example.test'
  const user = { id: 1, username: 'reader' }
  const id = await save(url, user, 'old')
  const server = servers().servers.find((s) => s.id === id)!
  const denied = () => Response.json({ errors: [{ message: 'expired', extensions: { code: 'UNAUTHENTICATED' } }] })
  let respond!: (response: Response) => void
  const pending = new Promise<Response>((resolve) => {
    respond = resolve
  })
  const fetch = spyOn(globalThis, 'fetch').mockReturnValueOnce(pending).mockResolvedValueOnce(denied())
  try {
    const request = apiOf(server).request(SignOutDocument)
    expect(await save(url, user, 'fresh')).toBe(id)
    const current = apiOf(server)
    respond(denied())
    await expect(request).rejects.toThrow('expired')
    expect(tokenOf(id)).toBe('fresh')
    expect(secure.get(`token.${id}`)).toBe('fresh')
    expect(apiOf(server)).toBe(current)

    await expect(current.request(SignOutDocument)).rejects.toThrow('expired')
    expect(tokenOf(id)).toBeNull()
  } finally {
    fetch.mockRestore()
  }
})

test('an unreadable token leaves the server signed out until cleanup finishes and sign-in saves a new token', async () => {
  expect(servers().signedIn.has(restored.id)).toBe(false)
  const saving = save(restored.url, { id: restored.userId, username: restored.username }, 'new')
  expect(secure.has('token.restored')).toBe(false)
  finishDelete()
  expect(await saving).toBe(restored.id)
  expect(secure.get('token.restored')).toBe('new')
})

test('forget cannot erase an immediate sign-in to the same account', async () => {
  const url = 'https://again.test'
  const user = { id: 3, username: 'reader' }
  const id = await save(url, user, 'old')
  forget(id)
  expect(await save(url, user, 'fresh')).toBe(id)
  expect(secure.get(`token.${id}`)).toBe('fresh')
})

test('signing in with the task registered initializes only new inboxes', async () => {
  for (const id of [...servers().signedIn]) forget(id)
  const account = { id: 1, username: 'reader' }
  const a = await save('https://a.test', account, 'a')
  const b = await save('https://b.test', account, 'b')
  last = { [a]: 1 }
  const posted: number[] = []
  mock.module('expo-background-task', () => ({}))
  mock.module('expo-task-manager', () => ({ defineTask: () => {}, isTaskRegisteredAsync: async () => true }))
  mock.module('../modules/notify', () => ({
    postNotices: (_id: string, _name: string, items: { id: number }[]) => posted.push(...items.map((n) => n.id)),
  }))
  mock.module('./notifications', () => ({ InboxQuery: 'inbox' }))
  const { check, startBackgroundChecks } = await import('./background')
  const inbox = (...ids: number[]) => Response.json({ data: { notifications: { items: ids.map((id) => ({ id })) } } })
  const fetch = spyOn(globalThis, 'fetch')
    .mockResolvedValueOnce(inbox(10))
    .mockResolvedValueOnce(inbox(2))
    .mockResolvedValueOnce(inbox(11))
    .mockResolvedValueOnce(inbox(2))
    .mockResolvedValueOnce(inbox(11))
  try {
    await startBackgroundChecks()
    expect(last).toEqual({ [a]: 1, [b]: 10 })
    expect(fetch).toHaveBeenCalledTimes(1)
    await check()
    await check()
    expect(posted.sort((x, y) => x - y)).toEqual([2, 11])
  } finally {
    fetch.mockRestore()
  }
})
