// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { confirmAndGrab } from '../src/components/downloads'
import type { DownloadsQuery } from '../src/gql/graphql'
import type { EngineOverview, ReleaseCandidate } from '../src/lib/api'
import { canImportDownload } from '../src/lib/downloads'
import { Route } from '../src/routes/downloads'

type Download = DownloadsQuery['downloads'][number]

const DownloadsPage = Route.options.component!

const engine: EngineOverview = {
  version: '2.0',
  downloadRate: 0,
  uploadRate: 0,
  active: 0,
  killSwitch: null,
  listening: null,
  listenError: null,
  slowHours: false,
  downloadPath: '/downloads',
}

function client(downloads?: Download[]) {
  // Static rendering remounts the observer. Keep the error an already-mounted page would see.
  const qc = new QueryClient({ defaultOptions: { queries: { retryOnMount: false } } })
  qc.setQueryData(['engine'], engine)
  if (downloads) qc.setQueryData(['downloads'], downloads)
  return qc
}

function render(qc: QueryClient) {
  return renderToStaticMarkup(
    <QueryClientProvider client={qc}>
      <DownloadsPage />
    </QueryClientProvider>,
  )
}

async function failDownloads(qc: QueryClient) {
  await expect(qc.fetchQuery({
    queryKey: ['downloads'],
    queryFn: () => Promise.reject(new Error('Network failed')),
    retry: 2,
    retryDelay: 0,
  })).rejects.toThrow('Network failed')
}

test('shows a retry after the initial downloads query exhausts its retries', async () => {
  const qc = client()
  const pending = render(qc)
  expect(pending).not.toContain('Retry')
  expect(pending).not.toContain('No downloads yet')

  await failDownloads(qc)
  const failed = render(qc)
  expect(failed).toContain('Couldn’t load downloads')
  expect(failed).toContain('Retry</button>')
  expect(failed).not.toContain('No downloads yet')
})

test('shows the empty state after a successful downloads query', async () => {
  const qc = client()
  await qc.fetchQuery({ queryKey: ['downloads'], queryFn: () => [] })

  const html = render(qc)
  expect(html).toContain('No downloads yet')
  expect(html).not.toContain('Retry')
})

function download(fields: Partial<Download> = {}): Download {
  return {
    id: 1,
    category: 'EPISODES',
    name: 'Cached torrent',
    seriesId: null,
    seriesName: null,
    title: null,
    poster: null,
    episodes: [],
    source: null,
    size: null,
    savePath: '/downloads',
    state: 'DONE',
    importState: 'DONE',
    importError: null,
    importMode: null,
    error: null,
    addedAt: 1,
    finishedAt: 2,
    importedAt: 3,
    requestedBy: null,
    live: null,
    seedGoal: { ratio: null, seconds: null, idleSeconds: null },
    ...fields,
  }
}

test('keeps cached downloads visible when a background refresh fails', async () => {
  const qc = client([download()])

  await failDownloads(qc)
  const html = render(qc)
  expect(html).toContain('Cached torrent')
  expect(html).not.toContain('Retry')
})

test('a completed download that failed to restore shows its restore error and cannot be imported', () => {
  const failed = download({
    state: 'FAILED',
    importState: 'FAILED',
    error: 'Could not restore torrent after restart',
    importError: 'The library was unavailable',
  })

  const html = render(client([failed]))
  expect(html).toContain('Could not restore torrent after restart')
  expect(html).not.toContain('The library was unavailable')
  expect(canImportDownload(failed)).toBe(false)
})

test('a completed paused download with a failed import can be imported again', () => {
  const paused = download({ state: 'PAUSED', importState: 'FAILED' })

  expect(canImportDownload(paused)).toBe(true)
  expect(canImportDownload({ ...paused, finishedAt: null })).toBe(false)
  expect(canImportDownload({ ...paused, importState: 'DONE' })).toBe(false)
})

function renderSeeding(goal: Download['seedGoal']) {
  const seeding = download({
    state: 'SEEDING',
    seedGoal: goal,
    live: {
      stage: 'SEEDING',
      paused: false,
      progress: 1,
      downloadRate: 0,
      uploadRate: 0,
      done: 100,
      uploaded: 50,
      ratio: 0.5,
      peers: 0,
      seeds: 0,
      seedingSeconds: 120,
      eta: null,
      pieces: [],
    },
  })
  return render(client([seeding]))
}

test('shows an idle-only cutoff and reserves no end set for unlimited seeding', () => {
  const idle = renderSeeding({ ratio: null, seconds: null, idleSeconds: 300 })
  expect(idle).toContain('idle cutoff 5 min')
  expect(idle).not.toContain('no end set')

  const unlimited = renderSeeding({ ratio: null, seconds: null, idleSeconds: null })
  expect(unlimited).toContain('no end set')
})

test('shows the ratio, time and idle cutoff together when all are configured', () => {
  const combined = renderSeeding({ ratio: 2, seconds: 3600, idleSeconds: 300 })
  expect(combined).toContain('ratio 0.50 of 2.0')
  expect(combined).toContain('time limit 1 h')
  expect(combined).toContain('idle cutoff 5 min')
  expect(combined).not.toContain('no end set')
})

function candidate(size: number, warnings: string[]): ReleaseCandidate {
  return {
    batch: false,
    release: {
      title: 'Show 4th_unknown_18',
      source: 'test',
      link: 'magnet:?xt=urn:btih:abc',
      infoHash: null,
      size,
      seeders: 10,
      leechers: null,
      published: null,
      page: null,
    },
    attributes: {
      group: null,
      resolution: 1080,
      codec: null,
      source: null,
      dualAudio: false,
      version: 1,
      proper: false,
      tenBit: false,
    },
    episodes: [{ season: 1, episode: 5 }],
    verdict: {
      accepted: false,
      score: 0,
      rejections: ["Couldn't resolve this show's season and episode; choose them manually or search again"],
      warnings,
      nonstandard: false,
    },
  }
}

test('cancelling the large download confirmation after manual assignment leaves the queue unchanged', async () => {
  const huge = candidate(60 * 1024 ** 3, ['60.0 GiB per episode'])
  const prompts: Array<{ title: string; body?: string; confirm?: string }> = []
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    huge,
    async (opts) => {
      prompts.push(opts)
      return false
    },
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(false)
  expect(prompts).toHaveLength(1)
  expect(prompts[0].body).toContain('60.0 GiB per episode')
  expect(grabbed).toHaveLength(0)
})

test('confirming the large download warning after manual assignment proceeds with the chosen episode', async () => {
  const huge = candidate(60 * 1024 ** 3, ['60.0 GiB per episode'])
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    huge,
    async () => true,
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(true)
  expect(grabbed).toHaveLength(1)
  expect(grabbed[0].episodes).toEqual([{ season: 1, episode: 5 }])
})

test('normal-sized manually assigned release proceeds without confirmation', async () => {
  const normal = candidate(2 * 1024 ** 3, [])
  let asked = false
  const grabbed: ReleaseCandidate[] = []

  const ok = await confirmAndGrab(
    normal,
    async () => {
      asked = true
      return false
    },
    (c) => grabbed.push(c),
  )

  expect(ok).toBe(true)
  expect(asked).toBe(false)
  expect(grabbed).toHaveLength(1)
  expect(grabbed[0].episodes).toEqual([{ season: 1, episode: 5 }])
})
