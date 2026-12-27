// SPDX-License-Identifier: AGPL-3.0-or-later
// Media from the RSS and Torznab sources (web's AddMedia.tsx): a card for each
// release, and the sheet that downloads one into a library. A long press says
// more about it, as web's hover card does.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Check, Clock, Download, ExternalLink, Send } from 'lucide-react-native'
import { useState } from 'react'
import { Linking, Text, View } from 'react-native'
import { Squircle } from '../effects/Squircle'
import { Tilt } from '../effects/Tilt'
import { graphql } from '../gql'
import type { AddMediaKind, LibraryKind } from '../gql/graphql'
import { useGo } from '../nav'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { toast } from './Feedback'
import { Img } from './Img'
import { Section } from './Page'
import { Row } from './Row'
import { Sheet } from './Sheet'
import { Button, ErrorText, Field, Input, Press, Select } from './ui'

export const AddMediaQuery = graphql(`
  query AddMedia($query: String, $kind: AddMediaKind, $source: String) {
    addMedia(query: $query, kind: $kind, source: $source) {
      hasSources
      sources
      errors
      libraries {
        name
        kind
        managed
      }
      recommendations {
        ...AddMediaItemFields
      }
      shows {
        ...AddMediaItemFields
      }
      movies {
        ...AddMediaItemFields
      }
      books {
        ...AddMediaItemFields
      }
      music {
        ...AddMediaItemFields
      }
    }
  }

  fragment AddMediaItemFields on AddMediaItem {
    id
    kind
    title
    rawTitle
    subtitle
    year
    poster
    overview
    format
    source
    size
    seeders
    leechers
    published
    page
    link
    infoHash
    because
    inLibrary
    downloading
    requested
  }
`)

const AddMediaDownload = graphql(`
  mutation AddMediaDownload($input: AddMediaDownloadInput!) {
    addMediaDownload(input: $input) {
      id
    }
  }
`)

const RequestMedia = graphql(`
  mutation RequestMedia($input: NewMediaRequest!) {
    requestMedia(input: $input) {
      id
      state
    }
  }
`)

export interface MediaLibraryOption {
  name: string
  kind: LibraryKind
  managed: boolean
}

export interface MediaItem {
  id: string
  kind: AddMediaKind
  title: string
  rawTitle: string
  subtitle?: string | null
  year?: number | null
  poster?: string | null
  overview?: string | null
  format?: string | null
  source: string
  size?: number | null
  seeders?: number | null
  leechers?: number | null
  published?: number | null
  page?: string | null
  link: string
  infoHash?: string | null
  because?: string | null
  inLibrary: boolean
  downloading: boolean
  requested: boolean
}

/** What someone may do with what they find: download it, or ask for it. */
export type MediaAction = 'download' | 'request' | null

export const MEDIA_KINDS: Record<AddMediaKind, { label: string; plural: string; libraryKind: LibraryKind }> = {
  SHOW: { label: 'Show', plural: 'Shows', libraryKind: 'VIDEO' },
  MOVIE: { label: 'Movie', plural: 'Movies', libraryKind: 'VIDEO' },
  BOOK: { label: 'Book', plural: 'Books', libraryKind: 'BOOKS' },
  MUSIC: { label: 'Music', plural: 'Music', libraryKind: 'MUSIC' },
}

export function formatBytes(bytes?: number | null): string | null {
  if (!bytes || bytes <= 0) return null
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  let value = bytes
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i += 1
  }
  return `${value >= 10 || i === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`
}

function facts(item: MediaItem): string {
  return [MEDIA_KINDS[item.kind].label, item.year, item.format, formatBytes(item.size)].filter(Boolean).join(' · ')
}

function source(item: MediaItem): string {
  return `${item.source}${typeof item.seeders === 'number' ? ` · ${item.seeders} seeders` : ''}`
}

function Cover({ item }: { item: MediaItem }) {
  const [broken, setBroken] = useState(false)
  if (item.poster && !broken) return <Img src={item.poster} style={{ flex: 1 }} onError={() => setBroken(true)} />
  return (
    <View className="flex-1 justify-end bg-panel p-3">
      <Text className="font-sans text-[15px] font-medium text-ink-2" numberOfLines={4}>
        {item.title}
      </Text>
    </View>
  )
}

export function MediaCard({
  item,
  width,
  may,
  square = false,
  showKind = false,
  onPick,
}: {
  item: MediaItem
  width: number
  may: MediaAction
  square?: boolean
  showKind?: boolean
  onPick: () => void
}) {
  const { tokens } = useTheme()
  const [details, setDetails] = useState(false)
  const size = formatBytes(item.size)
  const status = item.inLibrary
    ? { label: 'In your library', icon: <Check size={14} color={tokens['media-ink']} /> }
    : item.downloading
      ? { label: 'Downloading', icon: <Clock size={14} color={tokens['media-ink']} /> }
      : item.requested
        ? { label: 'Requested', icon: <Clock size={14} color={tokens['media-ink']} /> }
        : null
  const caption = item.because
    ? `Like ${item.because}`
    : showKind
      ? [MEDIA_KINDS[item.kind].label, item.year ?? item.format ?? size].filter(Boolean).join(' · ')
      : [item.subtitle || item.format || item.source, size].filter(Boolean).join(' · ')
  const hint = status?.label ?? (may ? `Tap to ${may}` : null)
  const Act = may === 'request' ? Send : Download
  return (
    <View style={{ width }}>
      <Tilt radius={14} style={{ width, aspectRatio: square ? 1 : 2 / 3 }} onPress={onPick} onLongPress={() => setDetails(true)}>
        <View className="flex-1 bg-raised">
          <Cover item={item} />
        </View>
        {status && (
          <View className="absolute right-2 top-2 flex-row items-center gap-1 rounded-md bg-media-shade/65 px-1.5 py-0.5">
            {status.icon}
            <Text className="font-sans text-2xs font-medium text-media-ink">{status.label}</Text>
          </View>
        )}
        {!status && may && (
          <View className="absolute bottom-2 right-2 h-7 w-7 items-center justify-center rounded-full bg-ink">
            <Act size={15} color={tokens.canvas} />
          </View>
        )}
      </Tilt>
      <Text className="font-sans mt-2 text-[13px] font-medium text-ink" numberOfLines={1}>
        {item.title}
      </Text>
      {caption ? (
        <Text className="font-sans text-xs text-ink-3" style={{ fontVariant: ['tabular-nums'] }} numberOfLines={1}>
          {caption}
        </Text>
      ) : null}
      <Sheet open={details} onClose={() => setDetails(false)}>
        <Heading item={item} lines={12} />
        {item.because && <Text className="font-sans mt-2.5 text-xs text-ink-2">Similar to {item.because}</Text>}
        <Text className="font-sans mt-2.5 text-xs text-ink-3">{item.rawTitle}</Text>
        {hint && (
          <View className="mt-3 flex-row justify-between gap-3 border-t border-line pt-2.5">
            <Text className="font-sans text-xs text-ink-3">{hint}</Text>
            <Text className="font-sans text-xs text-ink-3" style={{ fontVariant: ['tabular-nums'] }}>
              {source(item)}
            </Text>
          </View>
        )}
        {!status && may && (
          <Button
            variant="primary"
            size="lg"
            className="mt-4"
            icon={<Act size={18} color={tokens['on-accent']} />}
            onPress={() => {
              setDetails(false)
              onPick()
            }}
          >
            {may === 'request' ? 'Request' : 'Download'}
          </Button>
        )}
      </Sheet>
    </View>
  )
}

/** A shelf of releases; music is square. */
export function MediaLane({
  title,
  items,
  may,
  square = false,
  showKind = false,
  onPick,
}: {
  title: string
  items: MediaItem[]
  may: MediaAction
  square?: boolean
  showKind?: boolean
  onPick: (item: MediaItem) => void
}) {
  if (items.length === 0) return null
  const width = square ? 136 : 124
  return (
    <Section title={title}>
      <Row
        data={items}
        width={width}
        keyOf={(item) => item.id}
        render={(item) => <MediaCard item={item} width={width} may={may} square={square} showKind={showKind} onPick={() => onPick(item)} />}
      />
    </Section>
  )
}

function Heading({ item, lines = 4 }: { item: MediaItem; lines?: number }) {
  return (
    <View className="flex-row gap-4">
      <Squircle radius={10} className="bg-panel" style={{ width: 80, aspectRatio: item.kind === 'MUSIC' ? 1 : 2 / 3 }}>
        <Cover item={item} />
      </Squircle>
      <View className="min-w-0 flex-1">
        <Text className="font-sans text-[17px] font-semibold leading-snug tracking-tight text-ink">{item.title}</Text>
        {item.subtitle && <Text className="font-sans text-sm text-ink-2">{item.subtitle}</Text>}
        <Text className="font-sans text-sm text-ink-3" style={{ fontVariant: ['tabular-nums'] }}>
          {facts(item)}
        </Text>
        {item.overview && (
          <Text className="font-sans mt-2 text-[13px] leading-[21px] text-ink-2" numberOfLines={lines}>
            {item.overview}
          </Text>
        )}
      </View>
    </View>
  )
}

/** The download sheet for a picked release. */
export function MediaSheet({
  item,
  libraries,
  may,
  onClose,
}: {
  item: MediaItem | null
  libraries: MediaLibraryOption[]
  may: MediaAction
  onClose: () => void
}) {
  return (
    <Sheet open={!!item} onClose={onClose}>
      {item && <DownloadForm key={item.id} item={item} libraries={libraries} may={may} onClose={onClose} />}
    </Sheet>
  )
}

function DownloadForm({ item, libraries, may, onClose }: { item: MediaItem; libraries: MediaLibraryOption[]; may: MediaAction; onClose: () => void }) {
  const api = useApi()
  const qc = useQueryClient()
  const go = useGo()
  const { tokens } = useTheme()
  const meta = MEDIA_KINDS[item.kind]
  const asking = may === 'request'
  const matching = libraries.filter((l) => l.kind === meta.libraryKind && (l.managed || !asking)).sort((a, b) => Number(b.managed) - Number(a.managed))
  const [library, setLibrary] = useState(matching[0]?.name ?? '')
  const lib = matching.find((l) => l.name === library)
  const [note, setNote] = useState('')
  const ask = useMutation({
    mutationFn: () => api.request(RequestMedia, { input: { id: item.id, library, note: note.trim() || null } }),
    onSuccess: ({ requestMedia: made }) => {
      void qc.invalidateQueries({ queryKey: ['addMedia'] })
      void qc.invalidateQueries({ queryKey: ['requests'] })
      onClose()
      toast({ title: made.state === 'APPROVED' ? `Downloading ${item.title}` : `Requested ${item.title}`, image: item.poster, tone: 'ok', action: { label: 'See requests', run: () => go('requests') } })
    },
  })
  const download = useMutation({
    mutationFn: () =>
      api.request(AddMediaDownload, {
        input: {
          library,
          kind: item.kind,
          title: item.title,
          poster: item.poster ?? null,
          release: {
            title: item.rawTitle,
            source: item.source,
            link: item.link,
            infoHash: item.infoHash ?? null,
            size: item.size ?? null,
            seeders: item.seeders ?? null,
            leechers: item.leechers ?? null,
            published: item.published ?? null,
            page: item.page ?? null,
            categories: [],
          },
        },
      }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ['addMedia'] })
      void qc.invalidateQueries({ queryKey: ['downloads'] })
      onClose()
      toast({ title: `Downloading ${item.title}`, image: item.poster, tone: 'ok', action: { label: 'See downloads', run: () => go('downloads') } })
    },
  })
  return (
    <View>
      <Heading item={item} />
      <View className="mt-6 gap-4">
        <View>
          <Text className="font-sans text-xs text-ink-2">{item.rawTitle}</Text>
          <View className="mt-1 flex-row items-center gap-2">
            <Text className="font-sans text-xs text-ink-3" style={{ fontVariant: ['tabular-nums'] }}>
              {source(item)}
            </Text>
            {item.page && (
              <Press radius={6} onPress={() => void Linking.openURL(item.page!)} contentStyle={{ flexDirection: 'row', alignItems: 'center', gap: 4, paddingVertical: 4 }}>
                <Text className="font-sans text-xs text-ink-2">Source</Text>
                <ExternalLink size={12} color={tokens['ink-2']} />
              </Press>
            )}
          </View>
        </View>
        {may && matching.length > 0 && (!asking || matching.length > 1) && (
          <>
            <Field label="Library">
              <Select title="Library" value={library} options={matching.map((l) => ({ value: l.name, label: l.name }))} onChange={setLibrary} />
            </Field>
            {lib && !lib.managed && (
              <Text className="font-sans text-xs leading-[19px] text-warn">{lib.name} isn't managed; can't import into it until Managed is turned on in Settings.</Text>
            )}
          </>
        )}
        {asking && matching.length > 0 && !item.inLibrary && !item.requested && (
          <Field label="A note for the admin (optional)">
            <Input value={note} onChangeText={setNote} />
          </Field>
        )}
        {may && matching.length === 0 && (
          <Text className="font-sans text-sm text-ink-2">
            {asking
              ? `There's no ${meta.label.toLowerCase()} library things can be downloaded into yet.`
              : `No ${meta.label.toLowerCase()} library exists yet. Add one in Settings → Libraries first.`}
          </Text>
        )}
        {(download.error ?? ask.error) && <ErrorText>{((download.error ?? ask.error) as Error).message}</ErrorText>}
        {asking && (
          <Button
            variant="primary"
            size="lg"
            disabled={!library || ask.isPending || item.inLibrary || item.requested || item.downloading}
            onPress={() => ask.mutate()}
            icon={<Send size={18} color={tokens['on-accent']} />}
          >
            {item.inLibrary ? 'In your library' : item.requested ? 'Requested' : item.downloading ? 'Downloading' : ask.isPending ? 'Asking…' : 'Request'}
          </Button>
        )}
        {may === 'download' && (
          <Button
            variant="primary"
            size="lg"
            disabled={!library || download.isPending || item.downloading}
            onPress={() => download.mutate()}
            icon={<Download size={18} color={tokens['on-accent']} />}
          >
            {item.downloading ? 'Downloading' : download.isPending ? 'Starting…' : 'Download'}
          </Button>
        )}
      </View>
    </View>
  )
}
