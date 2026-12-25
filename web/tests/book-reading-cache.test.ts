// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { QueryClient } from '@tanstack/react-query'
import { type BookCard, type BookDetail, type Reading, patchReading } from '../src/books/api'
import { refreshLibrary } from '../src/lib/live'

const bookCard = (id: number, title: string, reading: Reading | null = null): BookCard => ({
  id,
  title,
  authors: [],
  series: null,
  seriesIndex: null,
  cover: null,
  length: 100,
  reading,
})

const reading: Reading = {
  position: 50,
  progress: 0.5,
  finished: false,
  updatedAt: 1000,
}

function makeClient() {
  return new QueryClient({
    defaultOptions: { queries: { staleTime: 30_000, refetchOnWindowFocus: false, retry: 1 } },
  })
}

async function visitLibraryB(saveInA: boolean) {
  const qc = makeClient()
  const bookA = bookCard(1, 'Book A')
  const bookB = bookCard(2, 'Book B')
  const updatedB = [bookB, bookCard(3, 'New Book B')]
  const freshAt = Date.now()
  qc.setQueryData(['books', 'library', 'A'], [bookA], { updatedAt: freshAt })
  qc.setQueryData(['books', 'library', 'B'], [bookB], { updatedAt: freshAt })

  await refreshLibrary(qc, 'B')
  expect(qc.getQueryState(['books', 'library', 'B'])?.isInvalidated).toBe(true)

  if (saveInA) patchReading(qc, bookA.id, reading)

  const stateB = qc.getQueryState(['books', 'library', 'B'])
  let fetches = 0
  const result = await qc.fetchQuery({
    queryKey: ['books', 'library', 'B'],
    queryFn: async () => {
      fetches++
      return updatedB
    },
  })
  const cachedA = qc.getQueryData<BookCard[]>(['books', 'library', 'A'])
  qc.clear()
  return { freshAt, stateB, fetches, result, cachedA, updatedB }
}

test('patchReading skips unrelated libraries and preserves pending invalidation on next visit', async () => {
  const withoutSave = await visitLibraryB(false)
  const withSave = await visitLibraryB(true)

  expect(withoutSave.fetches).toBe(1)
  expect(withoutSave.result).toEqual(withoutSave.updatedB)

  expect(withSave.stateB?.isInvalidated).toBe(true)
  expect(withSave.stateB?.dataUpdatedAt).toBe(withSave.freshAt)
  expect(withSave.fetches).toBe(1)
  expect(withSave.result).toEqual(withSave.updatedB)
  expect(withSave.cachedA?.[0]?.reading).toEqual(reading)
})

test('patchReading preserves outstanding invalidation on the matching library and book', async () => {
  const qc = makeClient()
  const bookA = bookCard(1, 'Book A')
  const detailA = { ...bookA, description: null, published: null, language: null, publisher: null, isbn: null, library: 'A', addedAt: 0, contentUrl: '/content', filesUrl: '/files/' } as unknown as BookDetail
  const freshAt = Date.now()
  qc.setQueryData(['books', 'library', 'A'], [bookA], { updatedAt: freshAt })
  qc.setQueryData(['books', 'book', bookA.id], detailA, { updatedAt: freshAt })

  await refreshLibrary(qc, 'A')
  patchReading(qc, bookA.id, reading)

  expect(qc.getQueryData<BookCard[]>(['books', 'library', 'A'])?.[0]?.reading).toEqual(reading)
  expect(qc.getQueryData<BookDetail>(['books', 'book', bookA.id])?.reading).toEqual(reading)
  expect(qc.getQueryState(['books', 'library', 'A'])?.isInvalidated).toBe(true)
  expect(qc.getQueryState(['books', 'library', 'A'])?.dataUpdatedAt).toBe(freshAt)
  expect(qc.getQueryState(['books', 'book', bookA.id])?.isInvalidated).toBe(true)
  expect(qc.getQueryState(['books', 'book', bookA.id])?.dataUpdatedAt).toBe(freshAt)

  let fetches = 0
  await qc.fetchQuery({
    queryKey: ['books', 'library', 'A'],
    queryFn: async () => {
      fetches++
      return [bookA, bookCard(4, 'Added in A')]
    },
  })
  expect(fetches).toBe(1)
  qc.clear()
})
