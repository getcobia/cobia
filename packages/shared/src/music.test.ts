// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, expect, test } from 'bun:test'
import { type AudioEngine, DEFAULT_SETTINGS, type EngineEvents, type Item, type MusicTrack, type QueueInput, type RoomControl, createPlayer, fadeAfter, gainOf } from './music'

const track = (id: number, more: Partial<MusicTrack> = {}): MusicTrack => ({
  id,
  title: `Track ${id}`,
  artist: 'Artist',
  album: 'Album',
  albumId: 1,
  number: id,
  duration: 200,
  codec: 'flac',
  suffix: 'flac',
  size: 1000,
  file: `/file/${id}`,
  flac: `/flac/${id}`,
  sampleRate: 44100,
  cover: null,
  starred: false,
  gains: { trackGain: -6, trackPeak: 0.5, albumGain: -3, albumPeak: 0.9, pending: false },
  ...more,
})

const entries = (...tracks: MusicTrack[]) => tracks.map((t, i) => ({ uid: `u${i}`, track: t }))

test('album gain while an album plays in order', () => {
  const q = entries(track(1), track(2), track(3, { albumId: 9 }))
  expect(gainOf(0, q, DEFAULT_SETTINGS, false)).toBeCloseTo(10 ** (-3 / 20))
  expect(gainOf(2, q, DEFAULT_SETTINGS, false)).toBeCloseTo(10 ** (-6 / 20))
  expect(gainOf(0, q, DEFAULT_SETTINGS, true)).toBeCloseTo(10 ** (-6 / 20))
  expect(gainOf(0, q, { ...DEFAULT_SETTINGS, gain: 'off' }, false)).toBe(1)
})

test('gain never clips', () => {
  const q = entries(track(1, { gains: { trackGain: 6, trackPeak: 0.9, albumGain: null, albumPeak: null, pending: false } }))
  expect(gainOf(0, q, { ...DEFAULT_SETTINGS, gain: 'track' }, false)).toBeCloseTo(1 / 0.9)
})

test('no crossfade from one track of an album into the next', () => {
  const settings = { ...DEFAULT_SETTINGS, crossfade: 5 }
  const q = entries(track(1), track(2), track(7, { albumId: 2 }), track(4))
  expect(fadeAfter(0, q, settings)).toBe(0)
  expect(fadeAfter(1, q, settings)).toBe(5)
  expect(fadeAfter(2, q, settings)).toBe(5)
  expect(fadeAfter(3, q, settings)).toBe(0)
  expect(fadeAfter(1, q, DEFAULT_SETTINGS)).toBe(0)
})

class FakeEngine implements AudioEngine {
  rate = 48000
  loaded: { items: Item[]; start: number }[] = []
  lined: { after: string; items: Item[] }[] = []
  playing = false
  playCalls = 0
  here: { key: string; time: number } | null = null
  listeners = new Map<string, ((...args: never[]) => void)[]>()
  onLoad?: (items: Item[], start: number) => Promise<void> | void
  onPlay?: () => Promise<void> | void
  on<K extends keyof EngineEvents>(event: K, fn: EngineEvents[K]) {
    this.listeners.set(event, [...(this.listeners.get(event) ?? []), fn])
    return () => {}
  }
  emit<K extends keyof EngineEvents>(event: K, ...args: Parameters<EngineEvents[K]>) {
    for (const fn of this.listeners.get(event) ?? []) (fn as (...a: Parameters<EngineEvents[K]>) => void)(...args)
  }
  position() {
    return this.here
  }
  async load(items: Item[], start = 0) {
    this.loaded.push({ items, start })
    await this.onLoad?.(items, start)
    this.here = { key: items[0].key, time: start }
  }
  upcoming(after: string, items: Item[]) {
    this.lined.push({ after, items })
  }
  gain() {}
  async play() {
    this.playCalls++
    await this.onPlay?.()
    this.playing = true
  }
  pause() {
    this.playing = false
  }
  volume() {}
  stop() {
    this.playing = false
    this.here = null
  }
}

let players: { dispose(): void }[] = []
afterEach(() => {
  players.forEach((p) => p.dispose())
  players = []
})

function setup(queue: MusicTrack[] = [], second?: QueueInput[] | { measure?: (id: number) => Promise<MusicTrack> }) {
  const persisted = Array.isArray(second) ? second : undefined
  const overrides = Array.isArray(second) ? {} : (second ?? {})
  const engine = new FakeEngine()
  const store = new Map<string, string>()
  const saved: QueueInput[] = []
  const player = createPlayer<MusicTrack>({
    engine: () => engine,
    storage: { get: (k) => store.get(k) ?? null, set: (k, v) => (v == null ? store.delete(k) : store.set(k, v)) },
    queue: async () => {
      const latest = persisted?.at(-1)
      if (latest) return { ...latest, tracks: latest.tracks.map((id) => track(id)) }
      return { tracks: queue, current: 1, position: 42, shuffled: false, repeat: 'OFF' }
    },
    track: async (id) => track(id),
    measure: overrides.measure ?? (async (id) => track(id)),
    save: async (input) => saved.push(input),
    played: async () => {},
    nowPlaying: async () => {},
  })
  players.push(player)
  return { engine, player, saved, store }
}

test('refresh cannot overwrite a newer play or a paused queue edit', async () => {
  const { player, engine } = setup([track(8), track(9)])
  await player.music.play([track(1)])
  player.music.pause()
  await player.refreshFromServer()
  await player.music.play([track(7)])
  expect(player.current()?.track.id).toBe(7)
  player.music.pause()
  await Promise.all([player.refreshFromServer(), player.music.play([track(6)])])
  expect(player.current()?.track.id).toBe(6)
  expect(engine.loaded.at(-1)!.items[0].url).toBe('/file/6')
  player.music.pause()
  await Promise.all([player.refreshFromServer(), player.music.resume()])
  expect(player.current()?.track.id).toBe(6)
  player.music.pause()
  const pending = player.refreshFromServer()
  player.music.add([track(5)])
  await pending
  expect(player.getState().queue.map((e) => e.track.id)).toEqual([6, 5])
})

test('plays from the track asked for, with what comes next lined up', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2, { codec: 'wavpack', suffix: 'wv' }), track(3)], 0)
  const [{ items }] = engine.loaded
  expect(items.map((i) => i.url)).toEqual(['/file/1', '/flac/2', '/file/3'])
  expect(items[1]).toMatchObject({ ext: 'flac', size: 0 })
  expect(player.getState().playing).toBe(true)
  expect(engine.playing).toBe(true)
})

test('only a stop from the client being looked up cancels a remote handoff', async () => {
  for (const stopped of ['B', 'C']) {
    const { player, engine } = setup([track(8), track(9)])
    await player.music.play([track(1)])
    const pending = player.followRemote('B', 9, 42, false)
    await player.followRemote(stopped, null, 0, true)
    await pending
    expect(engine.playing).toBe(stopped === 'B')
    expect(player.getState().remote?.client ?? null).toBe(stopped === 'B' ? null : 'B')
  }
})

test('follows the engine to the next track', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  engine.emit('track', engine.loaded[0].items[1].key)
  expect(player.getState().index).toBe(1)
})

test('unshuffle restores occurrences with refreshed stars and loudness', async () => {
  const { player } = setup()
  const pending = track(2, { gains: { ...track(2).gains, pending: true } })
  await player.music.play([track(1), track(2), track(1)], 0)
  const original = player.getState().queue.map((e) => e.uid)
  player.music.update(pending)
  player.music.shuffle(true)
  player.music.update(track(1, { starred: true }))
  await Bun.sleep(0)
  player.music.add([track(4)])
  player.music.shuffle(false)
  const { queue, index } = player.getState()
  expect(queue.slice(0, 3).map((e) => e.uid)).toEqual(original)
  expect(queue.map((e) => e.track.starred)).toEqual([true, false, true, false])
  expect(queue[1].track.gains.pending).toBe(false)
  expect(index).toBe(0)
})

test('repeated tracks keep their original list occurrences and play from the chosen one', async () => {
  const { engine, player } = setup()
  const tracks = [track(1), track(2), track(1)]
  await player.music.play(tracks, 0, false, 'playlist:7')
  expect(player.current()?.source).toEqual({ list: 'playlist:7', index: 0 })
  expect(engine.loaded[0].items.map((item) => item.url)).toEqual(['/file/1', '/file/2', '/file/1'])
  const first = player.current()?.uid

  await player.music.play(tracks, 2, false, 'playlist:7')
  expect(player.current()?.source).toEqual({ list: 'playlist:7', index: 2 })
  expect(player.current()?.uid).not.toBe(first)
  expect(engine.loaded[1].items.map((item) => item.url)).toEqual(['/file/1'])

  player.music.shuffle(true)
  expect(player.current()?.source).toEqual({ list: 'playlist:7', index: 2 })
})

test('keeps lining up as each track starts', async () => {
  const { engine, player } = setup()
  await player.music.play([1, 2, 3, 4, 5, 6].map((id) => track(id)), 0)
  const [{ items }] = engine.loaded
  expect(items).toHaveLength(4)
  engine.emit('track', items[1].key)
  const last = engine.lined.at(-1)!
  expect(last.after).toBe(items[1].key)
  expect(last.items.map((i) => i.url)).toEqual(['/file/3', '/file/4', '/file/5'])
})

test('personal Repeat One does not change room order and survives leaving', async () => {
  const { player, engine } = setup()
  await player.music.play([track(1), track(2)])
  player.music.repeat('ONE')
  await player.music.enterRoom('room', { play() {}, pause() {}, seek() {}, skip() {}, add() {}, remove() {}, move() {} })
  await player.music.follow([track(4), track(5)], 0, 10, true)
  expect(engine.loaded.at(-1)!.items.map((i) => i.url)).toEqual(['/file/4', '/file/5'])
  await player.music.leaveRoom()
  expect(player.getState().repeat).toBe('ONE')
  await player.music.play([track(1), track(2)])
  expect(engine.loaded.at(-1)!.items.map((i) => i.url)).toEqual(['/file/1', '/file/1'])
})

test('repeating one track plays it again', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  player.music.repeat('ONE')
  engine.emit('ended')
  await Bun.sleep(0)
  expect(engine.loaded.at(-1)!.items[0].url).toBe('/file/1')
  expect(player.getState().playing).toBe(true)
})

test('joining near zero loads the room track before playing', async () => {
  for (const time of [0, 0.2]) {
    const { player, engine } = setup()
    await player.music.play([track(1)])
    await player.music.enterRoom('room', { play() {}, pause() {}, seek() {}, skip() {}, add() {}, remove() {}, move() {} })
    await player.music.follow([track(4)], 0, time, true)
    expect(engine.loaded.at(-1)!.items[0].url).toBe('/file/4')
    expect(engine.position()).toEqual({ key: player.current()!.uid, time })
    await player.music.follow([track(4)], 0, time + 0.1, true)
    expect(engine.loaded).toHaveLength(2)
  }
})

test('falls back to FLAC when the decoder can’t read a file', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1, { codec: 'mp3', suffix: 'mp3' })], 0)
  engine.emit('error', engine.loaded[0].items[0].key, 'bad')
  await Bun.sleep(0)
  expect(engine.loaded[1].items[0]).toMatchObject({ url: '/flac/1', ext: 'flac' })
  engine.emit('error', engine.loaded[1].items[0].key, 'bad')
  expect(player.getState().error).toContain('Track 1')
})

test('clearing a mirrored queue saves an empty personal queue for the next restore', async () => {
  const { player, saved } = setup()
  await player.restore()
  await player.music.play([track(1)])
  await player.followRemote('B', 1, 42, false)
  player.music.clear()
  expect(player.getState().remote).toBeNull()
  await Bun.sleep(10)
  expect(saved).toEqual([{ tracks: [], current: 0, position: 0, shuffled: false, repeat: 'OFF' }])
  const next = setup([track(8), track(1)], saved)
  await next.player.restore()
  expect(next.player.current()).toBeNull()
})

test('lines up again when the queue changes', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)], 0)
  player.music.playNext([track(5)])
  const last = engine.lined.at(-1)!
  expect(last.items.map((i) => i.url)).toEqual(['/file/5', '/file/2'])
})

test('resume reloads a refreshed track or offset but reuses an unchanged paused decoder', async () => {
  for (const id of [1, 9]) {
    const { engine, player } = setup([track(8), track(id)])
    await player.music.play([track(8), track(1)], 1)
    player.music.pause()
    await player.refreshFromServer()
    await player.music.resume()
    expect(engine.loaded.at(-1)!.items[0].url).toBe(`/file/${id}`)
    expect(engine.loaded.at(-1)!.start).toBe(42)
    player.music.pause()
    await player.music.resume()
    expect(engine.loaded).toHaveLength(2)
  }
})

test('picks up the queue where it was left, paused', async () => {
  const { engine, player } = setup([track(1), track(2)])
  await player.restore()
  const s = player.getState()
  expect([s.index, s.resumeAt, s.playing]).toEqual([1, 42, false])
  await player.music.resume()
  expect(engine.loaded[0].start).toBe(42)
  expect(engine.loaded[0].items[0].url).toBe('/file/2')
})
test('room entry and a simultaneous lifecycle flush both finish after one save', async () => {
  const { player, saved } = setup()
  await player.music.play([track(1)])
  const joining = player.music.enterRoom('room', { play() {}, pause() {}, seek() {}, skip() {}, add() {}, remove() {}, move() {} })
  await Promise.all([joining, player.flush()])
  expect(player.getState().room).toBe('room')
  expect(saved.map((q) => q.tracks)).toEqual([[1]])
}, 1000)

test('disposing settles a pending flush without saving', async () => {
  const { player, saved } = setup()
  await player.music.play([track(1)])
  const pending = player.flush()
  player.dispose()
  await pending
  expect(saved).toHaveLength(0)
}, 1000)

test('remembers settings', () => {
  const { player, store } = setup()
  player.music.settings({ crossfade: 4 })
  expect(JSON.parse(store.get('cobia.music')!).crossfade).toBe(4)
})

function deferred<T = void>() {
  let resolve!: (v: T) => void
  const promise = new Promise<T>((r) => (resolve = r))
  return { promise, resolve }
}

const pending = (id: number) => track(id, { gains: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null, pending: true } })

const noopRoom: RoomControl<MusicTrack> = {
  play() {},
  pause() {},
  seek() {},
  skip() {},
  add() {},
  remove() {},
  move() {},
}

test('rapid skips cancel stale in-flight jump during measure', async () => {
  const measures = new Map<number, ReturnType<typeof deferred<MusicTrack>>>()
  const { engine, player } = setup([], {
    measure: (id) => {
      const d = deferred<MusicTrack>()
      measures.set(id, d)
      return d.promise
    },
  })
  const first = player.music.play([pending(1), track(2), track(3)], 0)
  player.music.next()
  await Bun.sleep(0)
  expect(engine.loaded).toHaveLength(1)
  expect(engine.loaded[0].items[0].url).toBe('/file/2')
  expect(engine.playCalls).toBe(1)

  measures.get(1)!.resolve(track(1))
  await first
  expect(engine.loaded).toHaveLength(1)
  expect(engine.playCalls).toBe(1)
  expect(player.getState().index).toBe(1)
  expect(player.getState().playing).toBe(true)
})

test('rapid skips cancel stale in-flight jump during load', async () => {
  const loads: ReturnType<typeof deferred<void>>[] = []
  const { engine, player } = setup()
  engine.onLoad = () => {
    const d = deferred()
    loads.push(d)
    return d.promise
  }
  const first = player.music.play([track(1), track(2)], 0)
  player.music.next()
  expect(loads).toHaveLength(2)

  loads[0].resolve()
  await first
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)

  loads[1].resolve()
  await Bun.sleep(0)
  expect(engine.playCalls).toBe(1)
  expect(player.getState().index).toBe(1)
  expect(player.getState().playing).toBe(true)
})

test('pause cancels in-flight jump during measure and load', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p1 = player.music.play([pending(1), track(2)], 0)
  player.music.pause()
  expect(player.getState().waiting).toBe(false)
  m.resolve(track(1))
  await p1
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)

  const l = deferred()
  engine.onLoad = () => l.promise
  const p2 = player.music.play([track(1), track(2)], 0)
  player.music.pause()
  l.resolve()
  await p2
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)
  expect(player.getState().waiting).toBe(false)
})

test('clear cancels in-flight jump', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p = player.music.play([pending(1)], 0)
  player.music.clear()
  m.resolve(track(1))
  await p
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().queue).toHaveLength(0)
  expect(player.getState().playing).toBe(false)
})

test('enterRoom and leaveRoom cancel in-flight jump', async () => {
  const m1 = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m1.promise })
  const p1 = player.music.play([pending(1)], 0)
  await player.music.enterRoom('ABC', noopRoom)
  m1.resolve(track(1))
  await p1
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().room).toBe('ABC')
  expect(player.getState().playing).toBe(false)

  const l = deferred()
  engine.onLoad = () => l.promise
  const p2 = player.music.follow([track(2)], 0, 5, true)
  await player.music.leaveRoom()
  l.resolve()
  await p2
  expect(engine.loaded).toHaveLength(1)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().room).toBeNull()
  expect(player.getState().playing).toBe(false)
})

test('followRemote cancels in-flight jump', async () => {
  const m = deferred<MusicTrack>()
  const { engine, player } = setup([], { measure: () => m.promise })
  const p = player.music.play([pending(1)], 0)
  await player.followRemote('Feishin', 9, 15, false)
  m.resolve(track(1))
  await p
  expect(engine.loaded).toHaveLength(0)
  expect(engine.playCalls).toBe(0)
  expect(player.getState().playing).toBe(false)
  expect(player.getState().remote?.client).toBe('Feishin')
})

test('pause during play silences the engine when it finishes starting', async () => {
  const { engine, player } = setup()
  const gate = deferred()
  engine.onPlay = () => gate.promise
  const playing = player.music.play([track(1)], 0)
  await Bun.sleep(0)
  expect(engine.playCalls).toBe(1)
  player.music.pause()
  gate.resolve()
  await playing
  expect(player.getState().playing).toBe(false)
  expect(engine.playing).toBe(false)
})

test('sleep pauses at the local position, saves the intact queue and resumes there', async () => {
  const { engine, player, saved } = setup()
  await player.music.play([track(1), track(2)], 1)
  engine.here!.time = 52
  player.music.sleep(0)
  await Bun.sleep(10)
  expect(engine.playing).toBe(false)
  expect(player.getState()).toMatchObject({ playing: false, index: 1, resumeAt: 52, sleepTimer: null })
  expect(saved.at(-1)).toMatchObject({ tracks: [1, 2], current: 1, position: 52 })
  await player.music.resume()
  expect(player.shown()).toBe(52)
})

test('replacing and cancelling sleep restores upcoming tracks and prevents stale expiry', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1), track(2)])
  player.music.sleep(0)
  player.music.sleep('track')
  expect(engine.lined.at(-1)?.items).toHaveLength(0)
  player.music.sleep(null)
  expect(engine.lined.at(-1)?.items.map((i) => i.url)).toEqual(['/file/2'])
  await Bun.sleep(5)
  expect(engine.playing).toBe(true)
})

test('end of track stops before repeat, even after seeking, and saves the completed position', async () => {
  const { engine, player, saved } = setup()
  await player.music.play([track(1), track(2)])
  player.music.repeat('ALL')
  player.music.sleep('track')
  player.music.seek(190)
  await Bun.sleep(0)
  expect(engine.loaded.at(-1)?.items).toHaveLength(1)
  engine.emit('ended')
  await Bun.sleep(5)
  expect(engine.playing).toBe(false)
  expect(saved.at(-1)).toMatchObject({ tracks: [1, 2], current: 0, position: 200, repeat: 'ALL' })
  await player.music.resume()
  expect(player.getState().index).toBe(1)
  expect(engine.playing).toBe(true)
})

test('room sleep ignores sync until local play without controlling other listeners', async () => {
  const { engine, player, saved } = setup()
  const tracks = [track(1), track(2)]
  const unexpected = () => { throw new Error('sent a room command') }
  await player.music.enterRoom('room', { play: unexpected, pause: unexpected, seek: unexpected, skip: unexpected, add: unexpected, remove: unexpected, move: unexpected })
  await player.music.follow(tracks, 0, 100, true)
  player.music.sleep('track')
  await player.music.follow(tracks, 1, 0, true)
  await player.music.follow(tracks, 1, 8, true)
  expect(engine.playing).toBe(false)
  expect(player.getState()).toMatchObject({ roomAsleep: true, index: 0 })
  expect(saved).toEqual([])
  await player.music.toggle()
  await player.music.follow(tracks, 1, 10, true)
  expect(engine.playing).toBe(true)
  expect(player.shown()).toBe(10)
})

test('a late load does not wake playback after a deadline', async () => {
  const { engine, player } = setup()
  const loading = Promise.withResolvers<void>()
  engine.load = () => loading.promise
  const playing = player.music.play([track(1)])
  player.music.sleep(0)
  player.checkSleep()
  loading.resolve()
  await playing
  expect(engine.playing).toBe(false)
})

test('the last track keeps its existing end marker when sleep is set', async () => {
  const { engine, player } = setup()
  await player.music.play([track(1)])
  player.music.sleep('track')
  expect(engine.lined).toHaveLength(0)
  engine.emit('ended')
  expect(player.shown()).toBe(200)
  expect(engine.playing).toBe(false)
})
