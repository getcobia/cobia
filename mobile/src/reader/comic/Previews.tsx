// SPDX-License-Identifier: AGPL-3.0-or-later

import { fileUrl } from '@cobia/shared/books'
import { pagesOf, previewsOf } from '@cobia/shared/comics'
import { Text } from 'react-native'
import { type BookDetail, useBookContent } from '../../books'
import { Img } from '../../components/Img'
import { Section } from '../../components/Page'
import { Row } from '../../components/Row'
import { Press } from '../../components/ui'
import { Squircle } from '../../effects/Squircle'
import { useRead } from '../../nav'
import { thumb } from './Controls'

const WIDTH = 104

/** A comic's pages on its own page, from about where it's been read to, each to start reading from. */
export function Previews({ book, at }: { book: BookDetail; at: number | null }) {
  const { data: doc, error } = useBookContent(book.content)
  const read = useRead()
  if (error) return null
  const pages = doc && pagesOf(doc)
  return (
    <Section title="Pages">
      <Row
        data={previewsOf(at ?? 0, pages?.length ?? book.length)}
        width={WIDTH}
        keyOf={(i) => i}
        render={(i) => (
          <Press accessibilityLabel={`Read from page ${i + 1}`} radius={10} onPress={() => read(book.id, i + 1)} style={{ width: WIDTH }}>
            <Squircle radius={10} edge className="bg-raised" style={{ aspectRatio: 0.7 }}>
              {pages && <Img src={thumb(fileUrl(book.files, pages[i].src), 120)} contentFit="cover" style={{ flex: 1 }} />}
            </Squircle>
            <Text className={`font-sans mt-1.5 text-center text-xs ${i === at ? 'font-medium text-ink' : 'text-ink-3'}`} style={{ fontVariant: ['tabular-nums'] }}>
              {i + 1}
            </Text>
          </Press>
        )}
      />
    </Section>
  )
}
