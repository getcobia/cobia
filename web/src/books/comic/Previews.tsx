// SPDX-License-Identifier: AGPL-3.0-or-later

import { useQuery } from '@tanstack/react-query'
import { fileUrl } from '@cobia/shared/books'
import { pagesOf, previewsOf } from '@cobia/shared/comics'
import { Link } from '../../components/Link'
import { Section } from '../../components/Page'
import { Row } from '../../components/Row'
import { Squircle } from '../../components/Squircle'
import { type BookDetail, contentQuery } from '../api'
import { thumb } from './Controls'

/** A comic's pages on its own page, from about where it's been read to, each to start reading from. */
export function Previews({ book, at }: { book: BookDetail; at: number | null }) {
  const { data: doc, isPending } = useQuery(contentQuery(book.content))
  if (!doc && !isPending) return null
  const pages = doc && pagesOf(doc)
  return (
    <Section title="Pages">
      <Row>
        {previewsOf(at ?? 0, pages?.length ?? book.length).map((i) => (
          <Link key={i} to="/read/$id" params={{ id: String(book.id) }} search={{ page: i + 1 }} aria-label={`Read from page ${i + 1}`} className="group block w-29 shrink-0 snap-start outline-none">
            <Squircle radius={10} edge className="aspect-[0.7] bg-raised transition-transform duration-200 ease-out group-hover:-translate-y-0.5 group-focus-visible:ring-2 group-focus-visible:ring-focus">
              {pages && <img src={thumb(fileUrl(book.files, pages[i].src), 120)} alt="" loading="lazy" decoding="async" className="size-full object-cover" />}
            </Squircle>
            <p className={`mt-1.5 text-center text-xs tabular ${i === at ? 'font-medium text-ink' : 'text-ink-3'}`}>{i + 1}</p>
          </Link>
        ))}
      </Row>
    </Section>
  )
}
