// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderToStaticMarkup } from 'react-dom/server'
import * as ui from '../src/components/ui'

mock.module('../src/components/Credits', () => ({ Credits: () => null }))
const { Skipped, skippedQuery } = await import('../src/routes/settings')

const realFetch = globalThis.fetch

afterEach(() => {
  globalThis.fetch = realFetch
})

function makeClient() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, retryOnMount: false } },
  })
  client.setQueryData(['settings'], { libraries: [] })
  return client
}

function renderSkipped(client: QueryClient) {
  return renderToStaticMarkup(
    <QueryClientProvider client={client}>
      <Skipped />
    </QueryClientProvider>,
  )
}

function json(body: unknown) {
  return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json' } })
}

test('shows a retryable load error when the skipped files query fails, keeping the successful empty state distinct', async () => {
  const client = makeClient()
  let calls = 0
  let failing = true
  globalThis.fetch = (async () => {
    calls += 1
    if (failing) return json({ errors: [{ message: 'Skipped files unavailable', extensions: { code: 'INTERNAL' } }] })
    return json({ data: { skippedFiles: [] } })
  }) as unknown as typeof fetch

  const pending = renderSkipped(client)
  expect(pending).not.toContain('Couldn’t load skipped files')
  expect(pending).not.toContain('Nothing skipped.')

  await expect(client.fetchQuery({ ...skippedQuery, retry: 1, retryDelay: 0 })).rejects.toThrow('Skipped files unavailable')
  expect(calls).toBe(2)

  const originalButton = ui.Button
  const retries: Array<() => void> = []
  const spy = spyOn(ui, 'Button').mockImplementation(((props: any) => {
    if (props.children === 'Retry' && typeof props.onClick === 'function') retries.push(props.onClick)
    return originalButton(props)
  }) as typeof ui.Button)

  const failed = renderSkipped(client)
  expect(failed).toContain('Couldn’t load skipped files.')
  expect(failed).toContain('Retry')
  expect(failed).not.toContain('Nothing skipped.')
  expect(retries).toHaveLength(1)

  failing = false
  retries[0]!()
  const retrying = renderSkipped(client)
  expect(retrying).toContain('Couldn’t load skipped files.')
  expect(retrying).toContain('disabled=""')
  for (let i = 0; i < 100 && client.getQueryData(skippedQuery.queryKey) === undefined; i++) await Bun.sleep(1)

  const retried = renderSkipped(client)
  expect(retried).toContain('Nothing skipped.')
  expect(retried).not.toContain('Couldn’t load skipped files')
  expect(retried).not.toContain('Retry')
  expect(calls).toBe(3)

  spy.mockRestore()
})
